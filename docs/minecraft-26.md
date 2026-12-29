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

Horizon's mod loader, its Mods pages, cosmetics, friends and online services are left out. `horizon-game/src/start.rs` starts the engine with an empty list of mods and never looks into the game's folder for any. The places where mods could join in are still in its code and do nothing.

## How the owner wants it (2026-12-29)

- 26.4.1 is a version you pick in Kestrel's launcher, not a separate program. Horizon gets full credit there and in the licenses.
- Home has the version above Play since 2026-12-29, and the choice stays. The launcher finds the build by itself in the folder `26.4.1` beside it. Cards with pictures are a preview that awaits the owner's word.
- The work stays on the branch `minecraft-26.4.1` until it is complete.
- Then in this order: bugs, PvP plugins, SkyBlock plugins.
- A plugin says which versions it is for (`versions` in [plugins](plugins.md#description)). One that is obsolete in 26.4.1 isn't there. So far these are only for 1.8.9: Item cooldowns, since 26.4.1 has and shows its own, and Replays, which has no recorder there.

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

- On 2026-12-29, the plugins that change the world, with pictures: names, their size, back and shadow, the timer over TNT, waypoints, hitboxes, dropped items, the color of hits, size of creatures, hidden heads, arms while eating, holding a map or compass, climbing, riding and rowing, blur, help for color blindness, the F3 screen, statistics, item details, hidden names, moving items by dragging and with the wheel. This found and fixed three faults: all worlds of your own shared one page of notes, the Journal opened the advancements, and names were gray in Kestrel's three looks.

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

Plugins: capes (no player had one), sparks and swirls, a selection from a real WorldEdit, skins of others, the free camera's second view, springs of the hotbar in motion.

Real sign-in, an online server, sounds, resource packs changed while playing, the Nether and the End with Kestrel's renderer, caves, long sessions, Mac and Linux.

## Known limits

- Chests have no Sort and Take all. Commands don't show how they are used or what is wrong with them. The wheel doesn't choose in a bundle.
- In Kestrel's three looks: creatures cast no shadows and carry no light, moving pictures don't fade between steps, and one picture with 64 pixels makes all blocks that large.
- Plugins do in 26.4.1 what they do in 1.8.9, except: a map in third person is held but not drawn larger, items in the left hand keep the new pose with Old animations, its switch for carpets does nothing, and the switch for tilting towards the hit does nothing because Minecraft does that itself.
- Items can be swept in the inventory, not in the creative one or in chests. Screenshots have the colors of the help for color blindness in them.
- Kestrel's page about progress opens Minecraft's own screen of advancements.
- A crosshair drawn by hand shows as a cross. The free camera stops at whole blocks and lacks the tripod.
- The speed page counts what the graphics card does for Horizon as nothing.
