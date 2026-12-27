# Shader packs

The game describes its world. A shader pack turns that into the picture, camera included.
Kestrel has five shaders. Players choose one in Settings, Graphics, and then a preset of it.

| Shader | Look | Presets |
| --- | --- | --- |
| [Competitive](../shaders/competitive) | Minecraft without fog, clouds, rain or anything else in the way | One |
| [Classic](../shaders/classic) | The same picture as Minecraft's, with Minecraft's video settings | Fast, Fancy |
| [Enhanced](../shaders/enhanced) | Minecraft with shadows, modern light and water, thick clouds and waving plants | 1 to 4 |
| [Fantasy](../shaders/fantasy) | A painting: strong colors, mist, northern lights. Water, fire and particles stay Minecraft's | 1 to 4 |
| [Photoreal](../shaders/photoreal) | As light, water, fire and weather are in reality | 1 to 4 |

Kestrel's wgpu renderer draws all five. For Competitive and Classic it uses the game's own meshes, light and fog (`crates/bridge/src/plain.rs`). The others share the files in [shaders/kestrel](../shaders/kestrel). What makes each one its own is `art.wgsl`: the sky, fog, clouds, lamp light, water colors and the way the picture is developed.

## See-through leaves

Competitive draws with fast graphics, where leaves are solid. Its switch under Clarity gives them their holes back and is off from the start. `Fixes.leaves` does it when the game sets up its terrain. The other shaders with fancy graphics always have them, and Classic follows its Graphics setting.

## Connected textures

Glass loses the edges between its blocks with every shader, and resource packs can connect more. `mod/src/kestrel/Connect.java` puts the right pieces into a block's shape before the game builds its terrain, so the renderer needs to know nothing about it. The switch is in each shader's own settings and is on from the start.

- Glass, stained glass and panes join by themselves. Their pieces are made from the resource pack's own picture. An edge wider than a 16th of the picture stays partly visible. The ends of panes that touch are left out.
- Packs bring rules in `mcpatcher/ctm` or `optifine/ctm`. Kestrel knows the methods `ctm`, `ctm_compact`, `horizontal`, `vertical`, `top`, `random`, `repeat` and `fixed`, with `matchTiles`, `matchBlocks`, `metadata`, `connect`, `faces`, `weight`, `weights`, `symmetry`, `innerSeams`, `biomes` and heights. The order of the 47 pieces was read from the template in OptiFine's documentation.
- Left out: the methods that lay a second picture over a block, the ones that mix horizontal and vertical, pieces that move, and rules about other rules' pieces.
- Together with the game's own there is room for 2048 pictures. Pieces beyond that keep the block's usual picture.

Tried on 2026-12-25 in one's own world: a glass wall with a hole and another block in it, two colors side by side, and panes, with Classic and Enhanced. A made-up pack with a number on each piece showed `ctm`, `horizontal`, `vertical`, `random` and `repeat` in the right places. Building 637 sections of terrain again took 142 to 154 ms with it and without it. Not tried: a real pack from the internet, zipped packs, the other methods, and the Nether.

## Skies from resource packs

`mod/src/kestrel/Skies.java` draws the skies that packs bring for OptiFine and MCPatcher, in `mcpatcher/sky/world0` or, if that is empty, `optifine/sky/world0`. It shows in Competitive and Classic, where Minecraft draws the sky. The other shaders have skies of their own.

- It knows `source`, the four times, the nine ways to `blend`, `rotate`, `speed`, `axis`, `days`, `daysLoop`, `weather`, `biomes`, `heights` and `transition`. It was written from the public description, and the order of the six sides from the template there.
- `sun.properties` and `moon_phases.properties` replace those two, with `source` and `blend`.
- The End has its own folder, `world1`. Its layers lie over Minecraft's sky there.

Tried on 2026-12-25 in one's own world with Classic: the labelled template pointed the right way to the north, east and top, and a real pack with nine layers changed from day to sunset to night. The other blends than `alpha`, `add` and `replace`, days, biomes and heights were not tried. A made-up pack showed its own sun, the right shape of the moon, and labelled sides in the End. Nothing was compared with OptiFine side by side.

## 3D skins

The outer layer of a player's skin (hat, jacket, sleeves, trouser legs) can have real depth: each of its pixels is a small raised block, with rims where a neighbor is missing. `mod/src/kestrel/Layers.java` builds it from the skin and hands it to the game in place of the flat shell, so every shader gets it, with light, shadows and the hand in first person. The switch is in each shader's settings. It is on from the start in Enhanced, Fantasy and Photoreal, and off in Classic and Competitive.

Tried on 2026-12-25 in one's own world with a made-up skin, in Classic and Enhanced: the arm in first person, and the player from the front, the back and the side. Players farther than 24 blocks keep the flat shell. Not tried: skins of real players, slim arms, several players at once, armor over it, and the other three shaders. Heads that lie or hang as blocks stay flat.

## Far view

Far view shows terrain beyond the render distance as simple hills, water and treetops, up to 32, 64 or 128 chunks away. It is in the settings of all five shaders and off from the start. The game keeps loading only its own render distance.

- `mod/src/kestrel/Far.java` tells Kestrel the average color of each block from above and from the side, the colors of the biomes, and each chunk the game has loaded. `crates/bridge/src/far.rs` keeps squares of two by two blocks from that: ground, water, treetops and where floating islands end below.
- In a world of the player's own, a second thread also reads its save, nearest chunks first. A chunk that can't be read is left out. Nothing is written.
- On a server, only what the server sent during this visit is there. Nothing is asked of it, and everything is forgotten in the next world.
- Squares grow from 2 to 16 blocks with their distance. Each steps aside when the game has built the section with its surface.
- Fog and haze move out as far as most directions have something to show, and only then.
- The Overworld only. Unexplored land isn't made up, so a new world shows nothing beyond at first.

Tried on 2026-12-25 with the software renderer in a world with about 1,500 by 1,500 explored blocks: all five shaders, both from memory and from the save after a new start. Enhanced ran at 6 to 7 frames a second there with it and without it, which says nothing about a real graphics card. Not tried: a real graphics card, a server, large builds, islands in the air and other resource packs. Far terrain casts no shadows and creatures don't show there.

## Make one

1. In the game's folder, make a folder such as `minecraft/game/shaders/mine`.
2. Copy `pack.json` from `shaders/kestrel` into it, and `art.wgsl` for a style of its own. Any other file is optional. Kestrel's own takes the place of missing ones.
3. Choose the pack in Settings, Graphics.

Edited files take effect within a second while the game runs. If a shader doesn't compile, the last working picture stays and the pause menu shows the error.

## Settings

`pack.json` defines every settings page. A control is a `slider`, `toggle` or `choice`. `when` hides it until another control has a given value. Presets list the values that differ from the defaults.

The launcher can arrange the pages for you. Under Plugins, open **Settings of a shader pack**, then choose a pack or make a new one. Drag settings into order, add, change and remove them and see the page as players will. Saving changes only the settings in `pack.json`. A change the game couldn't read is refused.

Each control is available to every shader as a number with the same name, such as `opt.fog`. Toggles are 0 or 1. Choices are their position in the list.

The renderer reads these itself: `fov`, `hand_fov`, `hand`, `bobbing`, `distance`, `shoulder`, `scale`, `smoothing`, `shadows`, `shadow_detail`, `shadow_range`, `bounce`, `shafts`, `bloom`, `sunlight`, `night`, `rays`, `ray_shadows`, `reflections`, `gloss`, `rainfall` and `flashes` and `far_view`. A pack that leaves one out gets Kestrel's default. For `shadow_detail`, the first choice is 1024 pixels and each further one doubles that.

## Files

| File | What it does |
| --- | --- |
| `materials.json` | What every block and item is made of |
| `common.wgsl` | Shared data and helpers: sky color, light levels, rays through the block grid |
| `surface.wgsl` | Records color, direction, material and light level of each visible point. Raises textures |
| `shadow.wgsl` | Depth as seen from the sun or moon |
| `rays.wgsl` | Rays that the graphics card follows itself |
| `bounce.wgsl` | Ray-traced indirect light |
| `mirror.wgsl` | Reflections on smooth surfaces and metals |
| `air.wgsl` | Light shafts and haze |
| `light.wgsl` | Combines all light, and draws sky, clouds, stars and fog |
| `water.wgsl` | Water, colored glass and ice |
| `flow.wgsl` | The simulations of fire, lava and water, worked out once per frame |
| `fluids.wgsl` | Height, slope and foam of water and lava at a place, from that simulation |
| `fire.wgsl` | Flames as a volume of moving hot gas |
| `storm.wgsl` | Lightning bolts |
| `particles.wgsl` | Smoke, sparks, drops, bubbles, motes and candle flames |
| `game.wgsl` | Adds what a game drew itself, such as creatures and the hand in the original game |
| `hand.wgsl` | Held item |
| `lens.wgsl` | Smoothing over time, exposure, bloom, tone, blur and sharpening |

## Materials

Every texture pixel has a direction, a height, a roughness, a reflection or metal, a glow, and how much light or water it lets in. Light follows these physically: metals reflect in their own color, rough surfaces blur what they reflect, leaves let the sun through, and rain darkens dirt but leaves a film on stone.

Resource packs can bring these in the LabPBR 1.3 layout, as `stone_n.png` and `stone_s.png` next to `stone.png`. Moving textures use the first frame of each. Items and creatures have no such maps.

For all other textures, Kestrel works them out from the picture and `materials.json`. A key there is a texture's name, `items/` and a name, or a part of one with `*`. The most exact one counts.

```json
"gold_ore": {"rough": 0.85, "raise": 0.5, "spots": {"pick": "vivid", "over": 0.3, "rough": 0.25, "metal": "gold"}}
```

| Name | Meaning |
| --- | --- |
| `rough` | 0 for a mirror, 1 for chalk |
| `vary` | How much smoother bright pixels are than dark ones |
| `metal` | `iron`, `gold`, `aluminum`, `chrome`, `copper`, `lead`, `platinum`, `silver` or `colored` |
| `shine` | How much something that isn't metal reflects head-on, usually 0.04 |
| `glow` | Up to 16. Dark pixels of a glowing texture stay dark |
| `soft`, `porous` | How much light passes through, and how much water it soaks up, from 0 to 1 |
| `raise` | How far bright pixels stand out. Less than zero turns that around |
| `spots` | Another material for some pixels: `vivid`, `bright`, `dark` or `warm` ones that exceed `over` |

A key that is a block number describes the block to light rays: `light`, `power`, `rough` and `metal`.

## Passes and textures of your own

`pack.json` can add up to eight of each. All files belong in the pack's folder.

```json
"textures": {"noise": {"file": "noise.png", "color": false}},
"passes": [
  {"name": "haze", "file": "haze.wgsl", "after": "light", "size": 0.5, "reads": ["depth", "scene"]},
  {"name": "grade", "file": "grade.wgsl", "after": "finish", "reads": ["scene"], "replaces": true}
]
```

- A pass is a fragment shader called `main`, or whatever `entry` says. It covers the whole picture and returns one color.
- `after` is `surface`, `light`, `water`, `settle` or `finish`. Colors are linear before `finish`.
- `reads` can name `depth`, `colors`, `normals`, `light_levels`, `matters` and `last`, which is the previous picture. `scene` works from `light` on and `bloom` at `finish`.
- With `replaces`, the result becomes the picture. Otherwise every shader can use it by the pass's name, as with textures. Kestrel declares what a file mentions.
- A pass that uses its own name gets its result from the last frame. So does any pass that runs earlier than the one it names.

## Hardware ray tracing

The Hardware ray tracing setting follows rays through the real shapes and textures of all loaded blocks, for bounce light, reflections and sun shadows. It needs a card with Vulkan ray queries. Others follow rays through the block grid instead, with the same settings. Colored glass tints the light that passes through it either way, and fire casts no shadow. Creatures cast shadows but don't show up in reflections unless they are also in the picture.

## What the game provides

- The eye: position, direction, first or third person, walking movement, and sprint zoom
- Block numbers and light levels for the loaded blocks: 96 × 256 × 96 in the Rust game, 256 × 256 × 256 in the original. Shaders get the size as `WORLD`. Use `block_at` to read a block safely
- Triangles for terrain, creatures, items, fluids and the held item, with their tiles
- Direction of the sun, world position, time, any fluid around the eye, and how hard it rains
- Whether this is the Overworld, the Nether or the End, how far a blinded player sees, the strength of night vision, and blocks being broken. Shaders read these from `frame.mood` and `frame.cracks`
- Up to 24 small lights with their place, reach, color and, for eyes, direction, in `frame.lights`. `frame.more.x` is how many there are. The original game sends glowing and burning creatures, fireballs, end crystals and experience orbs
- How strong a thunderstorm is, and the lightning bolts in the air with their place, age and shape. They light the clouds and the ground. The Lightning flashes setting dims that light
- How much rain falls, in `frame.more.y`. Clouds need about 16 seconds to form or clear, and `frame.side.w` says how closed they are. The Rain and Lava and fire settings choose between the game's own look and Kestrel's
- What just happened, such as a broken block, a footstep, a blast or a potion, with its place, speed and color. The renderer turns that into smoke, chips, sparks and drops that fall, bounce and drift. Music notes stay the game's own, and the Particles setting brings back all the others too
- How high flames burn in front of the player's eyes, in `frame.burns.x`

[crates/render](../crates/render/src/draw.rs) defines this as `Scene`, and as `Given` for a game that shares the drawing. Any game that fills it in can use the renderer.

The Rust game still draws fire, particles, experience orbs, explosions, cracks and the block outline over the finished picture.
