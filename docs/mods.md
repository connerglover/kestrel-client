# Mods of other clients

The owner listed what Kestrel should have on 2026-12-23, with pictures of Lunar and OneClient. This is every mod on those pictures and where it stands. Kestrel makes its own version of each. Nothing is taken from those clients.

# The owner's list

| Wanted | State |
| --- | --- |
| Old animations | Done. Block hitting, held items and third person, each with switches for kinds of items |
| Third person animations | Done, after Not Enough Animations. Eating, maps, ladders, reins, rowing, looking at a compass, and smooth changes between poses, each with a switch. Only what 1.8.9 has: no crawling or shields |
| Armor status | Done. Each piece, four ways to show wear, order, colors, arrows for a bow |
| Combo, CPS, FPS, ping, day counter | Done, with their own options and the shared look |
| Coordinates | Done. Direction beside the numbers, biome in its color, chunks, light, the other dimension |
| Toggle sprint and sneak | Done. No faster flying, since that changes the game |
| Zoom | Done. Wheel, press once, glide, mouse speed, smooth camera |
| Keystrokes | Done. Arrows, spacing, corners, colors, sprint |
| Potion effects | Done. Level, order, time, red at the end, pictures |
| Compass and direction | Done before |
| Crosshair, all in one | The two plugins are one, with outline, dot, inverting, black or white by what is behind each spot, and third person. You can draw your own with lines and circles, begin with one of 20, turn it and share it as a code. It can react to creatures and players in reach, to drawing a bow and to your own health |
| Block indicator (WAILA) | Done. The block you look at, whether your tool can harvest it, how long it takes and how far you are |
| Block overlay | Done. The outline has color, strength and width, and one side or the whole block can be filled. Left out: showing it through other blocks |
| Waypoints | Done. Places in the notes show on the compass and in the world, with a beam, a name and the distance |
| Item counter | Done. Any items you name, and Supplies counts the usual ones |

# Already there

| In other clients | In Kestrel |
| --- | --- |
| Better Advancements | Progress in the menu: the achievements as a tree with search, and what each one needs |
| Better Stats | Progress in the menu: items, creatures and everything else the game counts. Eight numbers can stay on the HUD |
| Better Block Entities | Chests, ender chests, signs and heads that don't move are drawn a section at a time. Banners wave, so they stay as they were |
| Controlify | Every button and eight parts of a radial menu can do anything the game or a plugin has a key for. A guide on the screen, a keyboard to type with, vibration, looking by moving the controller, flick stick, measured dead zones, slots that catch the pointer, a battery warning and settings for each controller. Missing: setting up a controller that SDL doesn't know, resistance in DualSense triggers, and two controllers at once |
| Freecam | A plugin: flying straight or gliding, speeds, what the camera flies through, where it starts, nine cameras that stay, moving yourself meanwhile, full brightness, stopping on damage and holding yourself in place. Off on every server while Kestrel keeps to servers' rules. Missing: turning fog off |
| Immersive Hotbar | Settings of three plugins, off at first. Hotbar: items that grow and shrink when they arrive or are used and tilt with the switch, smooth or bouncy, with a strength and a size for the chosen one. Item name: gliding in. Experience: a bar that fills smoothly and sparks with a new level. Minecraft 1.8.9 has no second hand |
| Pickup Notifications | Picked up items: names with their rarity, experience, how many lines at once while the rest waits, and the picture's side. Place, size, background and shadow belong to every HUD plugin |
| Screenshot Gallery | The Screenshots page in the journal: large with the arrow keys, over the whole screen, copying, deleting, and showing the file in its folder. It loads 24 at a time |
| Boss bar, scoreboard, tab editor, action bar, titles, chat, health, hunger, air, hotbar, F3 display | A plugin each |
| Motion blur, fullbright and night vision | Settings, View, with every look |
| Freelook, FOV changer, hurt cam, damage tint, hitboxes, nametags, particle changer, time and weather changer, low fire, held item position | Plugins |
| Clock, stopwatch, playtime, memory, reach, momentum, saturation, server address, resource pack, inventory | Plugins |
| Screenshots, sticky notes | Pages in the menu |
| Player and match stats | PvP stats in the menu, about your own hits only |
| Render tweaks, lighting, fog, skies, color saturation, waving, better screens, GUI blur, smooth scrolling | The renderer, the looks and the menus |
| Custom themes, HUD editor, GUI scale | Themes, the interface editor and text size |

# Belongs to the renderer or the game's own drawing

Built 2026-12-24 as plugins that say what the game draws: dropped items that lie down or face you, with their scale (item physics and 2D items), the color of the shine on items and armor (glint colorizer, shiny pots), chunk borders and the TNT timer. Freelook can start from the front or from your own eyes (snaplook). Tried in one's own world with Classic and Enhanced.

The rest was built 2026-12-25:

| Mod | In Kestrel |
| --- | --- |
| 3D skin layers | Built for every shader ([evidence](shaders.md#3d-skins)) |
| Wavy capes | Wavy capes. Tried with a made-up cape on the own player |
| Mount opacity, mob size | Hide clutter. Not for players |
| Smooth skies | Hide clutter, Black sky below sea level |

# Chat

Built 2026-12-24. The first three are off until the player turns them on.

| Mod | In Kestrel |
| --- | --- |
| AutoGG, AutoGL, AutoTip | Good game: the player's own words when a match ends or begins, and `/tip all` on Hypixel every 15 minutes |
| Auto text, command keys | Quick messages: five keys, each with a message or a command |
| Popup events | Answer invites: a key accepts an invite and another declines it |
| Compact chat | Chat: the same message again adds a number to the last one |
| Hypixel autocomplete | Tab in the chat finishes `/play`, `/party`, `/friend` and `/guild` on Hypixel. The list was written from memory |

Only messages from the server start them, so other players can't. Hypixel's rules don't name such helpers as allowed. Whether to use them there is up to the player, and the notes say so. Tried in one's own world with messages made for it. Never tried on Hypixel or any other server.

# Small helpers

Built 2026-12-24 and tried in one's own world.

| Mod | In Kestrel |
| --- | --- |
| Stream hider, name hider | Hide names: You and Player instead of names in chat, the player list, the scoreboard, labels and signs, and if wanted without the skins of others and the server address. Names that a server splits with color codes stay |
| Sound subtitles | Subtitles: what you hear and from which side, on the HUD. On Hypixel without the side |
| Sound tweaks, sound filters | Single sounds: 16 kinds, each from silent to twice as loud |
| Now playing | Now playing: the song or video of another app, with its picture. Themes see it and plugins don't |
| Mouse Tweaks | Settings, Controls: Shift and drag moves each stack you pass, dragging a stack gathers its kind, the wheel moves single items, and dragging with the right button leaves one more in a slot each time you come back to it |
| AppleSkin | Food and air: Saturation, with a gold edge and what the food in your hand would add |
| Custom text | Your text: three lines on the HUD |
| Confirm disconnect | Settings, Menus, Ask before leaving a server. Checked only in a test of the menu, not on a server |
| Tooltip scroll, overflow tooltips | Long descriptions move until they fit the window, and get smaller when they still don't. Nothing to scroll |

# From the comparison with other clients

Research on 2026-12-25 looked at what players use in other clients, launchers and PvP mods. Built the same day and tried in one's own world:

| Common elsewhere | In Kestrel |
| --- | --- |
| Overlay remover, clean view, arrow remover, own potion particles | Clutter |
| Low health alert, low block alert, armor alert | Warnings, with a sound and red corners |
| Pickup log | Pickups |
| Mouse strokes | Strokes |
| Height limit | Build limit |
| FOV by cause, bobbing only the hand | FOV |
| Hitbox color, width and kinds | Hitboxes |
| Label background, shadow, hiding with the HUD | Name tags |
| Directional hurt tilt | Hurt camera |
| Fire hidden with Fire Resistance | Low fire |
| Hotbar wheel off, reversed or without going around | Hotbar |
| Protection in percent | Armor |
| World time from the real clock | Time |
| Weather changer with rain and storms | Weather changer |
| Particles on every hit | Particles |
| Countdown after a pearl or an apple | Item cooldowns, with the times your server uses |
| Logo or picture on the HUD | Your picture, a PNG in the folder `pictures` |
| Sliding hotbar | Hotbar |
| Messages that stay longer, a sound for your name | Chat |
| Search in the creative menu | Kestrel's creative menu |
| Mouse stays in place between chests, quieter in the background | Settings, Controls and Sound |

Added later that day and tried the same way:

| Common elsewhere | In Kestrel |
| --- | --- |
| Chat tabs, private messages, faces, sliding messages | Chat. The tab Private knows the game's whispers and lines such as "From Alex:" |
| Filters for joins, leaves and achievements, a key to see more messages | Chat |
| Hit color by kind | Hit color, another one for players |
| Held item tooltips | Item name, Show what it can do |
| Potion effect filter | Effects, only the good or the bad ones |
| Scoreboard numbers and background, player list options | Scoreboard and Player list |
| OptiFine resource packs | Done, with models and skin features. [What works and what doesn't](real-game.md#optifine-resource-packs) |
| Resource packs in folders | Up to three folders deep. The list says which folder |
| Sound device | Settings, Sound. It belongs to the computer, not to a profile |

Added after that, the same day:

| Common elsewhere | In Kestrel |
| --- | --- |
| Minimap | Map: the highest blocks around you, turned with you or with north on top, and the places from your notes. No players and no creatures. It doesn't show under a roof such as the Nether's |
| Entity list | Creatures in sight: how many of each kind you see. Nothing behind walls, nothing invisible and no players |
| WorldEdit selection (WorldEditCUI) | WorldEdit selection. While it is on, it tells servers that it can show one. Boxes are exact, other shapes get the box around them |
| Discord status | Discord status: that you play, for how long and, if you want, on which server. Off at first. It needs the number of an app that you or Kestrel's publisher made on Discord |
| Play again | Play again: a key sends the command with which the server offered another match. Off at first |
| Clips, death replays | Replays: F8 keeps the last 30 seconds, and deaths, wins and defeats are marked in each replay ([how](real-game.md#replays)) |
| Boss bar without its bar | Boss health, Show the bar: off leaves only the text |
| Replays (ReplayMod) | Replays, off at first: records each world and server from when you join, and keeps the newest 20. Watch them from the Journal with a free camera or through the eyes of a player, pause, jump and play from an eighth to 8 times the speed. Fly along a camera path and save it as a video (AVI, 60 pictures a second, no sound) |
| Copy chat as a picture | In the chat's search, Copy as picture: the newest 20 of what was found |

The map and the list are off on Hypixel, unless the player turns off "Keep to servers' rules". Its [rules](https://support.hypixel.net/hc/en-us/articles/6472550754962/) don't name maps, and say that whatever doesn't clearly fit what they allow is forbidden.

The map, the list and the picture were tried in one's own world, the picture by reading the clipboard from another program. The outline was tried with made-up messages in WorldEdit's format, and never with a real server. The Discord status was tried with a program that stands in for Discord on Linux, not with Discord itself and not on Windows.

Not tried one by one: the warning sounds, each switch of Clutter, the tilt, the wheel's ways, Fire Resistance, label options, and the last row.

Freelook and the reach of your last hit are off on Hypixel since then, with the same setting. Its rules name perspective and player distance.

# Left out

| Mod | Why |
| --- | --- |
| Hypixel BedWars, Bridge, Info, Lobby and stats | They need a service or react to a server. Decide this while preparing for Hypixel |
| Urchin, tier tagger, social stats | They look up other players |
| Knockback trainer | It changes the game |
| Party voice, Mumble link, radio, lyrics | They need another program or service |
| Screenshot uploader | It needs somewhere to upload to |
| CrashPatch | The launcher already explains a crash and offers a start without plugins |
