# Minecraft 26.4.1

Started 2026-12-28. Kestrel runs in Minecraft 26.4.1 through a fork of [Horizon](https://github.com/horizon-rust/horizon), a Minecraft client in Rust. The fork is in `../kestrel-horizon`, branch `kestrel`. It isn't published, and neither are Minecraft's files, which the player's computer downloads from Mojang.

The owner's order: Kestrel's code comes first. Horizon does what Kestrel has no code for.

## Who does what

|Part|Done by|
|---|---|
|Rules of the game, network, saves, the shapes of blocks|Horizon|
|The world in Enhanced, Fantasy and Photoreal|Kestrel's renderer|
|The world in Competitive and Classic|Horizon's renderer with Kestrel's look, as 1.8.9 draws it with Minecraft's own|
|Creatures, items in the hand, particles|Horizon, lit by Kestrel in its three looks|
|HUD, main menu, pause menu, settings, quick menu, HUD editor, plugins|Kestrel|
|Chat, inventory, creative items, chest, furnace, crafting, hopper, dispenser|Kestrel|
|Other stations, signs, books, server dialogs|Horizon, with Minecraft's look|

Horizon's mod loader, its Mods pages, cosmetics, friends and online services are left out. The places where mods could join in are still in its code and do nothing.

## How it fits together

- `crates/bridge` has a feature `opengl`, on for 1.8.9. Without it, `inside.rs` draws on the device that the game has already. Both games use the same host, theme and plugins.
- In the fork, `crates/kestrel-seam` holds plain types that both sides know, and `crates/kestrel` turns them into what the host reads. The client only fills in what is on the screen and carries out what the host asks for.
- Kestrel is on when the variable `KESTREL_ADDON` names the add-on's folder. The launcher sets it.
- `python tools/kestrel_pack.py` in the fork makes the folder that the launcher starts. In the launcher it is added under Settings, game builds.
- The launcher keeps options of 26.4.1 apart from those of 1.8.9, so switching versions changes neither.

## Tried

All on 2026-12-28 on Windows with an RTX 5070 Ti, off-screen, with commands that press the same keys and buttons as a player.

- From the launcher: downloading Minecraft's files, preparing them and Kestrel's main menu, in 39 seconds.
- Every settings page, this world, opening it to the network (only this computer could reach it), screenshots, journal, quick menu, the widgets of the pause menu.
- Inventory: moving, dragging, shift-click, number keys, wearing armor, dropping outside, hints. Chest, furnace while it smelts, crafting table with the recipe list, hopper, dispenser. Creative items: groups, search, taking, the bin.
- Chat: messages, completing a command, a message with a hint and a command to click.
- All five shaders in a meadow at day, Competitive and Classic also at night in rain.

### Speed

1600 by 900, 24 chunks, the same place in a meadow, release build unless noted.

|Shader|Frames per second|
|---|---|
|Horizon alone, without Kestrel (quick build)|1677|
|Competitive (quick build)|1215|
|Classic (quick build)|1129|
|Enhanced|139|

Enhanced ran at 72 in the quick build before empty parts of the world were left out and the check for what is in the picture got shorter. The graphics card needs about 1.4 ms of 7.2 ms. The rest is the processor: half of it hands 3,565 separate draws to the driver, which one shared buffer for all sections would shorten.

## Not tried

Real sign-in, an online server, sounds, resource packs changed while playing, the Nether and the End with Kestrel's renderer, caves, long sessions, Mac and Linux.

## Known limits

- Chests have no Sort and Take all. Sweeping items with the wheel is missing. Commands don't show how they are used or what is wrong with them. The wheel doesn't choose in a bundle.
- In Kestrel's three looks: creatures cast no shadows and carry no light, moving pictures don't fade between steps, and one picture with 64 pixels makes all blocks that large.
- Plugins whose changes 26.4.1 doesn't carry out yet: moving hotbar, limbs, old third person, blur, particles, creature size, capes, how items drop, TNT timer, marks and waypoints in the world, hiding things, the far view, size and background of names, parts and colors of hitboxes, side tilt, red edge, mounts, colors for color blindness, quick items.
- A crosshair drawn by hand shows as a cross. The free camera stops at whole blocks and lacks the tripod.
- The speed page counts what the graphics card does for Horizon as nothing.
