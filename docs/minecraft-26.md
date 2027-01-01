# Minecraft 26.4.1

Started 2026-12-28. Sparrow runs in Minecraft 26.4.1 through a fork of [Horizon](https://github.com/horizon-rust/horizon), a Minecraft client in Rust. The fork is in `../kestrel-horizon`, branch `kestrel`, and on GitHub as the branch [`horizon-26.4.1`](https://github.com/connerglover/sparrow-client/tree/horizon-26.4.1). Minecraft's files are nowhere in it. The player's computer downloads them from Mojang.

The owner's order: Sparrow's code comes first. Horizon does what Sparrow has no code for.

## What may reach a player

26.4.1 reaches players the way Horizon does it. The owner decided this on 2027-01-01, after their attorney looked through it and called it the best choice.

|Part|How it gets to the player|
|---|---|
|Minecraft's own files, assets and tables|Never from Sparrow. The launcher downloads them from Mojang and `horizon-prepare` makes the rest on the player's computer|
|The rules of the game: movement, mobs, redstone|Rust code that Horizon's contributors wrote while reading Minecraft's code. It ships inside `kestrel-26.4.1.exe`, and its source is in the public branch `horizon-26.4.1`|

On 2027-01-01 Horizon's Nightly of the day before was compared with Mojang's files: none of its 4,365 files is one of Mojang's 57,296, and its programs hold none of Mojang's pictures or longer texts. The source must be public in the version that a build was made from, as the LGPL asks. Releases still wait for the owner's word.

## Who does what

|Part|Done by|
|---|---|
|Rules of the game, network, saves, the shapes of blocks|Horizon|
|The world in Enhanced, Fantasy and Photoreal|Sparrow's renderer|
|The world in Competitive and Classic|Horizon's renderer with Sparrow's look, as 1.8.9 draws it with Minecraft's own|
|Creatures, items in the hand, particles|Horizon, lit by Sparrow in its three looks|
|HUD, main menu, pause menu, settings, quick menu, HUD editor, plugins|Sparrow|
|Chat, inventory, creative items, chests and every station|Sparrow|
|Signs, books, command blocks, credits, questions about worlds, joining and losing a server|Sparrow|
|Progress, replays and their videos|Sparrow's pages, over what Horizon records|
|Server dialogs, the choice of a game mode with F3 and F4|Horizon, painted in Sparrow's colors|
|Start with the logo, places behind the menu, portals, small messages, controllers|Sparrow|
|[Hypixel's menus and games](hypixel.md), Online Play|Sparrow|

Horizon's mod loader, its Mods pages, cosmetics, friends and online services are left out. [Online Play](../server/online/README.md) is Sparrow's own and uses none of them. `horizon-game/src/start.rs` starts the engine with an empty list of mods and never looks into the game's folder for any. The places where mods could join in are still in its code and do nothing.

## How the owner wants it (2026-12-29)

- 26.4.1 is a version you pick in Sparrow's launcher, not a separate program. Horizon gets full credit there and in the licenses.
- Home has the version above Play since 2026-12-29, and the choice stays. The launcher finds the build by itself in the folder `26.4.1` beside it. Each version has a card with its own land.
- The work stays on the branch `minecraft-26.4.1` until it is complete.
- Then in this order: bugs, PvP plugins, SkyBlock plugins.
- A plugin says which versions it is for (`versions` in [plugins](plugins.md#description)), and so can a single setting. One that is obsolete in 26.4.1 isn't there. Only for 1.8.9: the old cooldowns, and the settings for tilting towards a hit and for carpets.
- Seven plugins for the newer way to fight are only in 26.4.1: attack charge, shield, totems (yours and those that others used up), item cooldowns, mace, elytra and off hand position. On servers with strict rules, such as Hypixel, what others used up stays empty.

## How it fits together

- `crates/bridge` has a feature `opengl`, on for 1.8.9. Without it, `inside.rs` draws on the device that the game has already. Both games use the same host, theme and plugins.
- In the fork, `crates/kestrel-seam` holds plain types that both sides know, and `crates/kestrel` turns them into what the host reads. The client only fills in what is on the screen and carries out what the host asks for.
- Sparrow is on when the variable `KESTREL_ADDON` names the add-on's folder. The launcher sets it.
- `python tools/kestrel_pack.py` in the fork makes the folder that the launcher starts. In the launcher it is added under Settings, game builds.
- The launcher keeps options of 26.4.1 apart from those of 1.8.9. The first start takes over those of 1.8.9 once (`kestrel-moved.txt` says that it did): full screen, field of view, volumes, frame limit, keys and the like. After that, switching versions changes neither.
- A place behind the menu is a replay of one moment, kept when you leave a world or server (`kestrel places/` in the game's folder). `kestrel_stage.rs` is the counterpart of `Stage.java`.
- Controllers are read by Sparrow's own thread (feature `pads` of `crates/bridge`), and `kestrel_pad.rs` does what `Pad.java` does. Horizon's own reading is off then.

## Tried

All on 2026-12-28 on Windows with an RTX 5070 Ti, off-screen, with commands that press the same keys and buttons as a player.

- From the launcher: downloading Minecraft's files, preparing them and Sparrow's main menu, in 39 seconds.
- Every settings page, this world, opening it to the network (only this computer could reach it), screenshots, journal, quick menu, the widgets of the pause menu.
- Inventory: moving, dragging, shift-click, number keys, wearing armor, dropping outside, hints. Chest, furnace while it smelts, crafting table with the recipe list, hopper, dispenser. Creative items: groups, search, taking, the bin.
- Chat: messages, completing a command, a message with a hint and a command to click.
- All five shaders in a meadow at day, Competitive and Classic also at night in rain.

- On 2026-12-29, the plugins that change the world, with pictures: names, their size, back and shadow, the timer over TNT, waypoints, hitboxes, dropped items, the color of hits, size of creatures, hidden heads, arms while eating, holding a map or compass, climbing, riding and rowing, blur, help for color blindness, the F3 screen, statistics, item details, hidden names, moving items by dragging and with the wheel. This found and fixed three faults: all worlds of your own shared one page of notes, the Journal opened the advancements, and names were gray in Sparrow's three looks.

- On 2026-12-29, the first known limits and the PvP plugins, with pictures: shadows of creatures, chests and dropped items, light from a held torch, a burning zombie and a blaze, Sort and Take all, choosing in a bundle with the wheel, what is wrong with a command, a crosshair drawn by hand, a free camera with nine places that stops at real shapes, moving items by dragging in a chest, hidden settings, wait of a pearl and a wind charge, shield up and down, a used totem, a falling mace and gliding with a rocket. This found one fault: the charge read the server's clock and stayed near 0.

- On 2026-12-29, the first SkyBlock plugins, with pictures, on a made-up scoreboard, line above the hotbar and drop message in a world of your own: health, defense and mana, coins, place, skill, slayer, drops, abilities and drill fuel. They disappear with the scoreboard, and Settings finds them. This found one fault: the message was thrown away because of the order of its parts.

- On 2026-12-29, the SkyBlock HUD in place of hearts, scoreboard and the line above the hotbar, on the same made-up scoreboard: bars with absorption, the strip, a skill, a full inventory, and lines of the scoreboard that Sparrow doesn't know. The usual HUD came back with the end of SkyBlock. This found one fault: what an ability cost never showed.

- On 2026-12-29, every screen that was still Minecraft's, with pictures. Stations: enchanting, anvil, brewing, smithing, grindstone, stonecutter, loom, cartography, crafter, beacon, trading, horse, donkey and llama. Signs (with their color), command blocks, books, lecterns and the credits. Progress and statistics. At the main menu: worlds from an older version, from a newer one and a damaged one. With a made-up server on the same computer: its rules, its resource pack, being turned away with a message, and one that doesn't answer.

- On 2026-12-29, the Familiar menus: the main menu, the game menu and Progress are Sparrow's, the inventory is Minecraft's. This found and fixed that the menus were Minecraft's own there.

- On 2026-12-29, replays: recording by itself, clips, the list, deleting, the bar with speeds and moments, jumping forward and back, a free camera, a path for the camera, and videos of the rest, of a clip and of the path. A video is an `.avi` with 60 pictures a second beside the replay, about 10 MB a second at 1600 by 900. This found and fixed: videos without a single picture, because Horizon waited for parts of the world that were recorded later, a replay that ended with Escape, and night vision that was missing in recordings.

- On 2026-12-30, after the owner's video showed that 26.4.1 still looked different from 1.8.9, with pictures: the start with the logo and the flight, the last world or server behind the menu with your whole character and the kestrel, flying to another place, joining a server through a portal and coming back to its place, a server that doesn't answer, skins, the menu of a spectator, the chart of F3, and what food in the hand gives back. Controllers with a pretended one: walking, turning, menus, the radial menu, the player list, the keyboard on the screen, dropping an item, scrolling and the settings page. A real controller was found and named, but not played with. This found and fixed: no place after leaving a server, only a head after spectating, a keyboard that stayed hidden behind the chat, and hints for sorting where nothing can be sorted.

- Also on 2026-12-30, in Enhanced, Fantasy and Photoreal with pictures: soul fire is blue, which was only wrong in Photoreal, and lightning has Sparrow's bolt and lights up the clouds and the ground. In Enhanced and Fantasy the game's own bolt was a dark stick, so they use Sparrow's too, also in 1.8.9, where that wasn't tried. Campfire smoke is as large as in Competitive, so an older note was wrong. This found and fixed: clouds, storm clouds and mist were 64 blocks too low, since they counted from a floor at 0.

- Also on 2026-12-30, [Hypixel](hypixel.md#tried) in a world of your own, and Online Play with two games, a third player in a script, Sparrow's server and a stand-in for Mojang, all on one computer and with made-up accounts. Nothing was contacted while it was off. Turning on, the five switches, turning off, and deleting, after which neither the server's file nor any friend's list had the player. Asking by name, accepting, a party of three, blocking. A friend joined a server, and the others followed out of a world of their own and out of a server. Capes, wings, hats and all six emotes on another player, a helmet in place of a hat and an elytra in place of a cape. The server stopped and came back, and both games found it again. This found and fixed: joining a server right after leaving another one left an empty menu, an elytra that was invisible with one of Sparrow's capes, blocking somebody kept both in one party, the question to follow was missing on the page with friends, and a game that starts inside of a server had the HUD without its plugins' settings until the first menu opened.

### SkyBlock

On 2026-12-29 all 48 plugins of [SkyBlock](skyblock.md) were built. These were seen in the game with pictures, in a world of your own with a made-up scoreboard, items, names above creatures and price lists:

- Maps: the hub with your face and names that leave room for each other, and a dungeon with rooms, doors and marks.
- Dungeon rows and score, a slayer quest with a box around the boss, a hotspot with its ring, a route, fairy souls.
- Tooltips with prices, upgrades and short enchantments. Worth of a chest and both sides of a trade. Levels, stars and locked slots, and the alert above the open inventory.
- Another picture, color, name and armor trim for your own items, in the hand, in the inventory and worn.
- Colors in the chat, hidden messages, and a mark where someone in the party said they are.
- Keys for the list of warps and for the page of the item under the mouse.
- The sets of a wardrobe on the player, the first place to dig for a fossil, the round menu, the map of all islands, stats in one line, and a resource pack with a picture for a SkyBlock item. Larger tooltips that the wheel rolls through.

This found and fixed: worn armor kept its real look, a trim only showed beside a real one, and names on the map covered each other. Later the same day: berberis, living metal, wooden buttons, wool in the dojo, glowing mushrooms, Jerry's ice and party chests were looked for in the wrong part of a block's name and could never be found, the size of tooltips did nothing, and the wheel rolled the list behind a tooltip.

Everything else is only tested with text written after Hypixel's format: puzzles, terminals, dungeon bosses, Kuudra, Diana, the Rift, chocolate, minigames, garden, mines, seasons, bazaar, auctions, party and scams. Three things need a server, so they were never seen at work: sending the answer of a sum on a sign, the pointer that stays between menus, and the middle button in menus. Profiles need Sparrow's server.

### Speed

1600 by 900, 24 chunks, the same place in a meadow, release build unless noted.

|Shader|Frames per second|
|---|---|
|Horizon alone, without Sparrow (quick build)|1677|
|Competitive (quick build)|1215|
|Classic (quick build)|1129|
|Enhanced|139|

Enhanced ran at 72 in the quick build before empty parts of the world were left out and the check for what is in the picture got shorter. Shadows of creatures then cost some of that again. On 2026-12-29 all sections moved into a few shared buffers, so the driver gets a few lists instead of thousands of draws: in another place, over the stage of smooth stone, the quick build went from 88 to about 140. The release build showed 169 there in Enhanced, 839 in Competitive and 978 in Classic (one reading each).

The same change reached 1.8.9: over the same six seconds in a new world, 1280 by 720 and 12 chunks, Enhanced takes 4.0 ms for a frame instead of 14.9.

The faster terrain of 1.8.9 needs OpenGL, so 26.4.1 keeps drawing with Sparrow's own device. On 2026-12-30, with both in one branch, Competitive and Classic were tried again: glass that is put up and taken away, water, leaves, the sea floor, and two places far apart.

### The store's cosmetics

Tried on 2026-12-31 with two games, the server for Online Play and a script in place of the store, on one computer with made-up accounts. What the script sold reached the running game at once, and a refund took it off in both games. The other player saw a flower crown, a snorkel, owl wings, a cape, an owl on the shoulder, a floating whale and seven emotes. On the main menu: seven of the 14 pets, and choosing one in Settings. All models are read without an error, but most were not looked at on a player.

This found and fixed: pictures smaller than 64 pixels had the wrong colors or were invisible, emotes had no guitar, broom or flag, the item in the hand covered those, a cape stuck out on the main menu, and another player from a shared world stood in front of your own there.

Your own companion doesn't show in first person. In 1.8.9 only menu pets exist, because Online Play is only in 26.4.1. Not tried: the real server with the real store.

### The bird by a name

Whoever uses Online Play sees a small bird by the names of other players who are on Sparrow right now: above their heads and in the list of players. "A bird by your name" under Online Play hides your own. 1.8.9 has no Online Play, so it has no birds.

Tried on 2026-12-31 with two made-up players on one computer: above heads in Classic and Enhanced, by day and night, in Sparrow's list of players, and the switch, which took the bird away at once. Not tried: the Familiar list, the game's own list, which gets a smaller bird, and a full lobby.

## Not tried

Speed page: the time of the card with Horizon's part in it. Totems that others used up. Plugins: capes (no player had one), sparks and swirls, a selection from a real WorldEdit, skins of others, the free camera's second view, springs of the hotbar in motion.

SkyBlock plugins on the real Hypixel.

Replays from a server, following another player, and a replay of someone who changes dimension. Being kicked while playing. Backing up a world from another version. The demo message. The small tests inside the fork's new files were never run, since testing all of Horizon takes too long here.

Online Play on a real server, with real accounts and with more than three players. Its button in the Familiar menus, Remove, No longer friends, and small windows. The real Hypixel.

Since 2026-12-30: playing with a real controller and its vibration, the sounds of the menu, another sound device, the note about a weak connection, copying a picture, and the icon on the taskbar.

Real sign-in, an online server, sounds, resource packs changed while playing, the Nether and the End with Sparrow's renderer, caves, long sessions, Mac and Linux.

## Known limits

- In Sparrow's three looks, one picture with 64 pixels makes all blocks that large, torch ends don't reach the renderer, and the beam of a beacon doesn't glow by itself.
- Plugins do in 26.4.1 what they do in 1.8.9, except: a map in third person is held but not drawn larger, and items in the left hand keep the new pose with Old animations.
- Items can be swept in the inventory and in chests, not in the creative one.
- Chat pictures are only made of plain letters, the F3 chart has no pie, skins with extra features (ETF) and the far view of 1.8.9 aren't there.
- Replays don't show the chat. Videos have no sound, as in 1.8.9.
- Words that belong to Minecraft, such as the question before an old world is upgraded, are in Minecraft's own wording and language.
- The contrast colors of the crosshair invert the picture instead.

