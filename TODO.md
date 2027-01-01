# Sparrow development build

Read the [brief](Sparrow-Goal.md), [acceptance ledger](docs/matrix.md) and [integrated plan](docs/design.md). The goal covers the full development build. No release or publication.

## Plan for the features the brief still asks for

The owner asked for this plan on 2026-12-22. New screens start as one clickable HTML preview for the owner's approval.

1. [x] Profiles and recovery. Each profile keeps its game settings, look, HUD, theme, plugins and account choice. Duplicate, rename, back up, restore and delete it in the launcher, or switch and back up in the game. Start without plugins is beside Play and offered after a crash. [Tried in the real launcher and game](docs/real-game.md#profiles) with test data. Still open: the owner's look at the screens, a signed-in account, and switching between profiles with different fullscreen choices in an open game. The owner approved the preview of all eight stages on 2026-12-23.
2. [x] First-run setup, import from other launchers with a preview, one page for files, and profiles and themes shared as files. [Tried in the real launcher and game](docs/real-game.md#first-setup-import-and-files) with test data. Still open: the owner's look at the screens, and folders of real Lunar, Badlion, Feather, Modrinth and MultiMC installs.
3. [x] PvP plugins. Frame graph, compass, inventory, graphics card, notifications, hand and item position, reactive crosshair, chat search, filters and copy, screenshot browser, notes, PvP stats and automatic profile switching. [Tried in the real launcher and game](docs/real-game.md#pvp-plugins-notes-and-chat) with test data and a stand-in player. Still open: the owner's look at the screens, real servers and the titles they use for results, and graphics cards that aren't from NVIDIA.
4. [x] Speed. A page that shows where the time goes, terrain hidden behind other terrain is left out, recommended settings in the launcher and the game, and adaptive quality. [Tried in the real game](docs/real-game.md#speed). Still open: the owner's look at the screens, a side-by-side session with Lunar, and other graphics cards. The profiler also showed that joining a world with 12 chunks runs at less than half speed for about 35 seconds. Minecraft still prepares its own copy of the terrain then, which Sparrow's looks don't use.
5. [x] Themes and editor. Rotation, masks, blend modes, glows, borders that stretch, theme or resource pack for each element, even spacing, locks, rulers and previews at other sizes. [Tried in the real game](docs/real-game.md#themes-and-the-editor). Still open: the owner's look at it, and dropping a picture on the game's window by hand.
6. [x] Plugin tools. Install by dropping a file, roll back, reload while running, test data and a designer for shader settings pages. [Tried in the real game](docs/real-game.md#plugin-tools), and the launcher's pages with tests and pictures. Still open: the owner's look at it, and dropping a plugin and arranging shader settings by hand.
7. [x] Accessibility and accounts. Screen reader, color blindness, controllers and several accounts. [Tried in the real launcher and game](docs/real-game.md#accessibility) with a made-up controller, a stand-in voice and made-up accounts. Built without a preview, since the owner asked not to be waited for. Still open: the owner's look at it, real screen readers, a real controller, and switching between several real accounts. Mojang approved Sparrow, and the owner signs in with a real account.
8. [x] Shipping. Installer, portable build, updater with rollback, automated builds, privacy and Philosophy pages. [Tried with real packages](docs/shipping.md#updates) on Linux and, for Windows, under Wine. Nothing is published. Built without a preview, since the owner asked not to be waited for. Still open: the owner's look at the pages, Windows itself, the automated builds on GitHub, and what only the owner can decide: where updates are, the key that signs them, and whether to pay for a certificate.

### The owner's list from 2026-12-26

- [x] Launch control can be turned off, in the launcher's general settings.
- [x] Edit HUD works in the main menu, with an example of everything that is on. Tried in a real game on Linux.
- [x] Lists in the HUD editor scroll. They were as long as their contents and hung out below the panel, and so did the launcher's list of profiles.
- [x] A click beside the launcher's small menus closes them and still does what it was for, and the button that opened one closes it.
- [x] The armor in the HUD has the color of what each piece is made of, from the helmet down to the boots. Minecraft's own icons stay as they are, and dyed leather has the color of plain leather.
- [x] The searches find plugins, pages and settings by other names, such as media for Now playing. A plugin names them in its `words`. Only in English so far.
- [x] The HUD editor took Now playing for a part of Minecraft, so it couldn't be turned off there.
- [x] On a server, terrain is only kept and searched as far as the server sends it ([evidence](docs/real-game.md#the-servers-render-distance)). Open: the gain on a real graphics card and a real server.
- [x] The F3 screen in groups with settings like BetterF3's.
- [x] What a server bans stays off there from the start, but the player can turn that off, and the plugin list says clearly that the server is the reason.
- [x] Not Enough Animations for 1.8.9: what the first person shows, others see in the third person too.
- [x] All of OptiFine's resource pack features: animated textures (Animatica), containers (OptiGUI), entity models (Entity Model Features), entity textures and skins (Entity Texture Features), items, colors, glowing parts and natural textures ([evidence](docs/real-game.md#optifine-resource-packs)). Open: a finished pack from the internet.
- [x] An achievements screen like Better Advancements, as a tree ([evidence](docs/real-game.md#progress)).
- [x] Statistics beyond PvP, like Better Stats: everything Minecraft counts, with items and creatures, and eight numbers for the HUD ([evidence](docs/real-game.md#progress)). Open: a real server.
- [x] Favorite worlds and servers that stay at the top, like Cherished Worlds (https://modrinth.com/mod/cherished-worlds).
- [x] Chests, signs and heads that don't move are drawn a section at a time, like Better Block Entities ([evidence](docs/real-game.md#chests-signs-and-heads)). Open: the gain on a real graphics card.
- [x] Controllers as completely as Controlify does it ([evidence](docs/real-game.md#accessibility)). Open: a real controller, a way to set up one that SDL doesn't know, and resistance in the triggers of a DualSense.
- [x] A deleted world goes to an archive for 30 days, where it can be brought back, and is only then removed. A box in the delete window removes it at once.
- [x] Every key as a plain list at the bottom of the controls page.
- [x] Freecam (https://modrinth.com/mod/freecam) as a plugin ([evidence](docs/real-game.md#freecam)). In replays the player flies already. On every server it stays off while "Keep to servers' rules" is on.
- [x] The hotbar moves with what you do, like Immersive Hotbar (https://modrinth.com/mod/immersive-hotbar), as settings of the plugins Hotbar, Item name and Experience, off at first ([evidence](docs/real-game.md#hotbar-and-pickups)).
- [x] What Pickup Notifications (https://modrinth.com/mod/pickup-notifications) has and Picked up items didn't: names, rarity, experience, waiting lines and the picture's side ([evidence](docs/real-game.md#hotbar-and-pickups)).
- [x] What Screenshot Gallery (https://modrinth.com/mod/screenshot-gallery) can do and Sparrow's screenshots page couldn't: filling the screen, arrow keys, showing the file in its folder, and deleting on Mac and Linux.
- [x] Time played beside every world and every server, like World Play Time (https://modrinth.com/mod/world-play-time-reborn).
- [ ] Clicks per second could be turned on without showing, and was missing in Edit HUD. A plugin's place that is missing from a changed HUD now comes back when the game starts. It is the likely cause, but the owner's file wasn't seen, so their look decides.

### Before stage 7: the look and the HUD (asked for on 2026-12-24)

- [x] The main menu shows where a server let the player in. [Tried with two games](docs/real-game.md#servers-in-the-main-menu), not on a real network.
- [x] Emoji that Minecraft can't draw no longer show in the scoreboard.
- [x] Words in the main menu can be read over bright scenes. Since 2026-12-24 they stand on dark plates instead of turning dark.
- [x] Decide the brand direction together. Chosen on 2026-12-24: pixels everywhere, with smooth letters only for sentences, in the colors of the bird.
- [x] Brand guidelines as a PDF with logos, colors, type, layout, icons, patterns and applications. The owner approved the [first draft](branding/README.md) on 2026-12-24. Its screens are examples that no reviewer has seen, so each needs its own preview and reviews. The HUD comes first.
- [x] A new launcher background instead of the generated picture, and useful content in the empty space. Built 2026-12-24 with test data, the owner's look is open. The background is one long flight that follows the clock of the computer without jumps: sunrise, day, sunset, and a lantern at night. `branding/source/scene.js` is the model.
  - The owner saw a preview of Home on 2026-12-24 and chose tabs on top instead of the sidebar, a list of what left this computer, and an account switcher. All three are built.
- [x] A start screen of Sparrow's own instead of Mojang's: animated in the launcher, only the logo in the game since the owner asked for that on 2026-12-24 ([evidence](docs/real-game.md#the-start-screen)). Not tried: Intel and AMD graphics, a really slow computer and large resource packs.
- [ ] The owner's list from 2026-12-24, after the new interface:
  - [x] Five separate shaders instead of looks, all drawn by Sparrow in wgpu: Competitive, Classic, Enhanced, Fantasy and Photoreal ([evidence](docs/real-game.md#how-the-world-is-drawn)). The owner's look is open. The shader is chosen in a dropdown, as the owner asked.
    - 120 FPS on a Celeron N3050 is a goal that nobody has measured. Its Windows driver has no Vulkan, which Sparrow needs, so that takes drawing through OpenGL first.
    - Not compared with Minecraft's picture: the Nether, other resource packs and other graphics cards. Rain and lightning in motion were only seen in still pictures.
  - [x] A better crosshair, with one of your own drawn on a grid. Tried in the game on 2026-12-24: drawing, beginning with a ready one, the color on a villager and closing in with a bow. Not tried: a real player, the code pasted by hand, and Hypixel, where reactions are off. It moves to its own page once the new settings are approved.
  - [x] Smooth crosshairs, black or white for each pixel, and even outlines. Asked for and built 2026-12-26 ([evidence](docs/real-game.md)). Not tried: 4K, other graphics cards, and "Black or white" with Sparrow's shaders.
  - [x] Sounds in the launcher, and an animation for every transition in it and in the game's menus. Asked for and built 2026-12-26 ([evidence](docs/real-game.md)). Open: the owner's ear and eye, on Windows.
  - [x] Performance and bug fixes known from other mods ([list](docs/real-game.md#fixes-of-performance-and-bug-fix-mods)). Faster light updates are `Lights.java`.
  - [x] Controls as a keyboard, Graphics beside a live scene with before and now side by side, and the crosshair on its own page. Built 2026-12-25 without waiting for the preview ([evidence](docs/real-game.md#controls-graphics-and-crosshair)). The owner's look is open.
  - [x] How Minecraft starts, reasons for crashes, desktop shortcuts, and media, sign-in and graphics card readings on Linux. Built 2026-12-25 ([evidence](docs/real-game.md#starting-the-game)).
  - [x] What is missing from Lunar, OneClient and Sk1er's list ([docs/mods.md](docs/mods.md)). What was left out has its reason there.
  - [ ] Asked for on 2026-12-24, later that evening:
    - [x] A now playing part on the HUD. Tried in the game with a real app.
    - [x] The menu's sounds and Minecraft's music stop while the player listens to something else, on from the start. Built, not checked by ear.
    - [x] Saturation and what food restores, as a setting of the food bar (AppleSkin). Tried with Sparrow's look, not with Minecraft's.
    - [x] Dragging over slots and the wheel in inventories (Mouse Tweaks), on from the start. Tried with a chest in one's own world.
    - [x] Connected textures in the renderer, on from the start (Continuity). Tried with glass and a made-up pack ([evidence](docs/shaders.md#connected-textures)). Not tried: a real pack.
    - [x] 3D skin layers with every shader. Built 2026-12-25, tried with Classic and Enhanced and a made-up skin ([evidence](docs/shaders.md#3d-skins)).
    - [x] A far view beyond the render distance, as a renderer setting (Distant Horizons). Built 2026-12-25 for explored land, tried with every shader on the software renderer only ([evidence](docs/shaders.md#far-view)). Its speed on a real graphics card is open.
    - [x] Profiles that load by server or world. Servers and all own worlds had rules before, and single worlds have them since 2026-12-25. Tried by tests.
    - [x] Widgets on the main menu too. Built 2026-12-25 ([evidence](docs/real-game.md#widgets-in-the-pause-menu)). The owner's look is open.
    - [x] Accounts and skins on one page of the main menu: skins left, the player in the middle, accounts right. Built 2026-12-25 ([evidence](docs/real-game.md#accounts-in-the-main-menu)). Tried with made-up accounts only. A switch between real ones and signing in from the game are open.
    - [x] Worlds, servers and New world in a window as large as the settings, with the player beside it. Built 2026-12-25.
    - [ ] In two early tries, a leaf and then a dark block stood in front of the player for a moment right after a switch. It didn't come back in four later ones, and the cause isn't known. On 2026-12-25 one way for it to happen was found and closed: only the two ends of the camera's move were checked for blocks, not the way between them. Tried with a single stone on that way and a slowed-down move. Whether that was the cause isn't proven, so this stays open.
  - [x] Raw mouse input, and a speed of its own for looking up and down. Built 2026-12-25 ([evidence](docs/real-game.md#the-mouse)). Raw input was tried with a made-up mouse, not in the game on Windows.
- [x] The window can be resized after leaving fullscreen, and the main menu's camera stays out of blocks. Built 2026-12-24 ([evidence](docs/real-game.md#the-main-menu)).
- [x] HUD in Minecraft's own size, with smaller corners. Growing with the window, as built first on 2026-12-24, was far too big on the owner's 1440p screen. Since the same day everything follows the game's GUI scale: letters are as high as the game's and a box is as high as a hotbar slot. At 2560 by 1440 and GUI size 2 a scoreboard of 15 lines takes 243 by 305 pixels, Minecraft's 214 by 290. Tried there and at 1280 by 720, both with GUI size 2, and in the HUD editor. Not tried in a game: other GUI sizes, the other HUD themes and a real boss's bar.
- [x] One theme for the whole HUD, set by the framework: Sparrow, Classic, Minecraft, or one the player makes with any color and any installed font. A plugin can get a theme of its own. Colors are picked by code or from ready-made ones. Instead of the preview's color wheel, a color's square opens three sliders for color, strength and brightness since 2026-12-25. Tried in the launcher and the game. The owner's look is open.
- [x] New players choose the HUD style when they first start. Sparrow's is chosen already and recommended. Tried in pictures and tests, not by a new player.
- [x] Plugins and settings in one window, with a plugin's settings under its row, and a quick menu on Right Shift. [Tried in the real game](docs/real-game.md#what-works). The owner's look is open. Settings are also beside each element while arranging.
- [x] Every older screen follows the [brand guidelines](branding/README.md), asked for on 2026-12-24. Both themes draw their buttons, switches, fields, lists, icons, letters and colors with a few shared parts, so those came first. The owner saw them in a preview on 2026-12-24 and chose night blue with cream for all of Sparrow, also the HUD's menus, and solid menus instead of glass. The owner approved the previews of the main menu, the inventory and the pause menu on 2026-12-24, and wants to keep the pause preview's death screen, which shows where your things are. The owner approved the settings preview that day too. The owner approved the other screens while playing that day too. The owner was shown the launcher pages that day, with the first setup, every question they ask and the page after signing in, and approved all of it: no light appearance anymore, plugin sources inside Plugins, and the setup's five steps. The owner was shown the HUD editor that day, which moves and themes whole elements and opens any of them, or a menu, to change single parts, and approved it: menus open in the same editor, and boxes grow with what is in them. Its bar must stay at the top in a small window. The owner was shown what plugins bring that day: HUD parts, pause widgets, colors, and a screen of their own inside Sparrow's frame, which plugins can't have yet. The owner approved all of it, also that Sparrow adjusts plugin colors that are hard to read. The owner approved the last preview, loading and lost connection, that day too, also a notice after 3 seconds without an answer and the offer to open a backup of a damaged world. The owner also dropped the agent reviews, so building has started. Built so far: the shared parts of both themes, so every page has the new colors, letters, icons, buttons, switches, sliders and fields. The game's settings window, HUD page and quick menu have their approved layout since 2026-12-24. So do the launcher's tabs, Home and the account switcher, tried in a real window with made-up accounts, and opening a world from Home was tried in a real game. A real second Microsoft account and real skins are untested. All other launcher pages, the first setup, its questions, search, messages and the page after signing in followed that day. They were looked at as pictures from 720 by 480 to 2560 by 1440 and pressed through by tests, and the launcher ran in a real window. Not tried: importing from a real launcher, a source on the internet and a real sign-in with the new page. A dialog closes before a wrong server or source address is reported, and the message then says what was wrong. The owner's look is open. The screens in the game got theirs one after another, the last ones on 2026-12-24, in these groups:
  - Menus in the game: the main menu with skins, worlds, servers and world creation is built since 2026-12-24 ([evidence](docs/real-game.md#the-main-menu)), and so is the quick menu. The owner's look is open. The pause menu with its widgets and the death screen followed that day ([evidence](docs/real-game.md#worlds-and-servers)). Loading and lost connection followed too ([evidence](docs/real-game.md#loading-and-lost-connection)). The inventory, creative inventory, chests, dispensers and hoppers have theirs since that day too ([evidence](docs/real-game.md#what-works)). Crafting, furnace, brewing, enchanting, anvil, beacon, trading, horses, chat, signs, books, command blocks and the credits followed that day. The owner's look is open.
  - Settings in the game: all settings pages, plugins, profiles, look and shaders, speed, resource packs, screenshots, notes, PvP stats and progress. All have their approved layout since 2026-12-24 ([evidence](docs/real-game.md#settings-and-the-journal)). The owner's look is open.
    - Fullbright and Motion blur are only in the graphics settings since 2026-12-24, as the owner decided. What a player set in the two old plugins moved to the settings. Since the five shaders, Fullbright belongs to Competitive and Classic, and Motion blur to the others.
  - Screens while playing: inventory, creative, chests, crafting, furnace, brewing, enchanting, anvil, beacon, trading, horse, chat, signs, books and credits.
    - One click that moves several items (recipes, choosing a trade, Sort and Take all) works in the player's own worlds only, as the owner decided on 2026-12-24. On servers the recipe lists only show what can be made.
  - The interface editor has its approved layout in the launcher and the game since 2026-12-24 ([evidence](docs/real-game.md#themes-and-the-editor)). It has no scenes to put behind the HUD, since the real world is there, and no "add a value" for texts. Copying a look leaves the scale out. The owner's look is open.
  - Plugins have screens, widgets and colors of their own since 2026-12-24 ([evidence](docs/real-game.md#plugin-tools)). Plugins can't save anything, so the example To do forgets its list. The owner's look is open.
  - Minecraft's own look stays for players who choose it: the familiar menus, and the HUD's Minecraft style.

### The owner's first test of stages 1 to 4 (2026-12-23)

Everything not listed here passed. All of it is built. The owner's second look is open.

- [x] A HUD that the player changed misses everything added to Sparrow's HUD later: frame graph, compass, inventory, notifications and speed panel.
- [x] The compass should look like Lunar's.
- [x] Nobody can tell what "Hand and items" does.
- [x] The whole chat should be Sparrow's, not only the field to type in.
- [x] Creative inventory: separate ways to the items and to the survival inventory, side by side, as in newer Minecraft versions.
- [x] Manage profiles in the game: duplicate, rename, delete, back up and restore. The launcher's way to do it is hard to find too.
- [x] Choose the theme of the game, not only the launcher's.
- [x] Profile switching is listed as a plugin, also when starting without plugins.
- [x] Familiar loses too many settings. It only has to be navigated like Minecraft's menus. Add a setting to change between both.
- [x] Files can't be dropped on the window.
- [x] Photoreal looks strange with resource packs.
- [x] Adaptive quality changes the light too much.
- [x] 214 FPS on an RTX 5070 Ti with Competitive, and wrong advice about the limit.
- [ ] 1.8.9 faster than OneClient, asked for on 2026-12-29: input delay first, 1.5 to 2 times shorter, and at least the same FPS. Offline it has more FPS and a shorter delay, but less than 1.5 times, and OneClient's slowest 1% is better ([evidence](docs/real-game.md#frames-between-two-pictures-of-the-screen)). Still open: both clients back to back on a quiet PC, a visible window, the slowest 1%, and the owner's look in real Hypixel Skywars.
- [x] Materials and light don't work on held items.
- [x] Remove the Classic theme.
- [x] Clicks per second below the mouse buttons of the keystrokes.
- [x] The light of a slime changed with its distance.
- [x] A torch in the hand gave no light.
- [x] Every part of Minecraft's HUD is a plugin that Sparrow draws, with a look that matches Minecraft's. [Evidence and gaps](docs/real-game.md#what-works).
- [x] Hearts, food, armor and bubbles of Sparrow's look are pixel icons, closer to Minecraft.
- [x] Remade main menu: the place where the player stopped playing, with their character, a bird, sounds and a skin picker. The owner approved the preview and asked for ambience without music. [Evidence and gaps](docs/real-game.md#the-main-menu). Still open: the owner's look at it in the game.
- [x] Monochrome by default, and the new bird as the logo everywhere.
- [x] One page for worlds and servers, from the approved preview. [Evidence and gaps](docs/real-game.md#worlds-and-servers). Still open: the owner's look at it in the game.
- [x] A portal on the way to servers and between their worlds, and no picture of another world while loading.
- [x] The pause menu blurs the game behind it.
- [x] Widgets in the pause menu, from the approved preview: a media player, a clock, six more and widgets from plugins. [Evidence and gaps](docs/real-game.md#widgets-in-the-pause-menu). Still open: the owner's look at it in the game, and the media player with real apps.
- [x] Old animations, sharing one look for all readouts, and more options for them. [Every mod of Lunar and OneClient](docs/mods.md) has its state there. Measured on 2026-12-23 in the original game: holding attack on a block no longer keeps blocking from starting, and the hand swings every four ticks. The mouse wheel for the zoom was only checked in tests.
- [x] The rest of the owner's list: the block indicator, block highlights, waypoints in the world and an item counter. Built 2026-12-25 without previews, since the owner asked not to be waited for ([docs/mods.md](docs/mods.md)). The owner's look is open.
- [x] What other clients and launchers have and Sparrow didn't (researched 2026-12-25). In the game: a map, replays, a status for Discord, and [every other mod with what was left out](docs/mods.md) and [fixes and speed](docs/real-game.md). In the launcher: resource packs from Modrinth, time played per profile, who is playing on the servers of the list, larger text, five languages, launch options, shortcuts, crash explanations, shared reports and signed updates. Built without previews, since the owner asked not to be waited for. The owner's look is open.
- [x] Skies that a resource pack brings for OptiFine, while Minecraft draws the sky ([what works](docs/shaders.md#skies-from-resource-packs)).
- Later: the comparison with Lunar.

Later, once the Rust port is good enough to ship: [make its Minecraft files on the player's computer](docs/prepare.md). Designed, not started.

Left out for now: Expert Mode, a plugin network, building plugins from source, cosmetics, music controls, skew, a timeline and movable editor panels.

Needed from the owner: a side-by-side session with Lunar for step 4, and sending the package to the Store for step 8.

### Every plugin made sure of (2026-12-26)

- [x] Every setting of all 82 plugins checked by a test, and nearly all of them in the game. Every number is written the same way, as a name, a number and a unit ([what was broken, and what wasn't tried](docs/real-game.md#every-setting-of-every-plugin)).
- [ ] The rest of them on Windows, with sound and on a server. The owner said on 2026-12-26 that they played several Skywars games on Windows and that it is pretty solid. Which plugins were on isn't known.

### Before the first release (2026-12-26)

- [x] Automatic memory by the computer and the resource packs ([how](docs/real-game.md#starting-the-game)).
- [ ] Automatic memory with large resource packs in a real game, on Windows and macOS.
- [x] Launch control: the steps of a start, the game's log and a way to stop a frozen game. The owner approved the preview on 2026-12-26 ([how](docs/real-game.md#launch-control)).
- [ ] Launch control on Windows and macOS: hiding once the game is open, and force close.

### Before 0.2.0 (2026-12-27)

The owner wants 0.2.0 to come with the 1.8.9 Rust port and with 26.4.1 and its SkyBlock support. Work on 26.4.1 fits in between. These come first:

- [x] Marks for deaths, wins and clips in replays, a recap with kills, time and wins in a row, a key for the same game again, and a boss bar without its bar ([evidence](docs/real-game.md#replays)).
- [ ] The same on Hypixel, in a match of the owner's.
- [x] The new name Sparrow instead of Kestrel, chosen by the owner on 2026-12-30: launcher, game, logo, guidelines, languages and installers ([what keeps the old one](docs/shipping.md#the-name)). Tried in the launcher and the 1.8.9 main menu. Not tried: the installers and packages.
- [x] The server for Online Play runs at `online.sparrowclient.com` since 2026-12-31. A made-up player from another computer was turned away after it asked Mojang, and the logs had nothing about them. Not tried there: two real players. Only a private test build of 26.4.1 for the owner and a friend has the address (2026-12-31). It starts, and with Online Play off it didn't contact the server. That build names folders of the computer that made it, so a public one needs the path remapping of `tools/pack.py`.
- [ ] The new name where only the owner can change it: the app at Microsoft for the sign-in, the app at Discord and the Store's page. The repository is `sparrow-client` since 2026-12-31.
- [x] Aim practice was built and taken out again on 2026-12-28: servers already have it. Only look at it again if Sparrow ever hosts a server. It is in git at 04e14af.

### After the 1.8.9 Rust port is complete

- [ ] Minecraft 26.4.1 through a fork of Horizon, for Hypixel SkyBlock and SMP. The owner approved the plan on 2026-12-28.
  - [x] Sparrow's renderer, HUD, menus, settings and plugins run in it, Horizon's mod loader is out, and the launcher downloads, prepares and starts it ([how and what was tried](docs/minecraft-26.md)).
  - [ ] Try a real sign-in and an online server, sounds, the Nether and the End, Mac and Linux.
  - [ ] The [known limits](docs/minecraft-26.md#known-limits), beginning with bugs. What plugins change is done since 2026-12-29.
  - [x] Fewer draws in Sparrow's three looks: all sections share a few buffers (2026-12-29, also in 1.8.9).
  - [x] Plugins say which versions of Minecraft they are for.
  - [x] Seven plugins for 1.9+ PvP (2026-12-29). Totems of others weren't tried, since that needs a second player.
  - [x] First 13 plugins for SkyBlock: stats, coins, place, pet, skill, commissions, slayer, dungeon, garden, timers, drops, abilities and drill fuel.
  - [ ] Try all SkyBlock plugins on the real Hypixel. The owner has to do that, with their account.
  - [x] A SkyBlock layout like Apec, approved and built on 2026-12-29 as the plugin SkyBlock HUD. Not tried yet: air under water, the cookie and potion warnings, other themes of the HUD, and moving its parts in the editor.
  - [x] Every screen of Minecraft in 26.4.1 is Sparrow's, with replays and their videos (2026-12-29, [what was tried](docs/minecraft-26.md#tried)).
  - [x] The parts of 1.8.9 that were overlooked: name and icon, start with the logo, places and portals behind the menu, skins, options taken over, controllers (2026-12-30, [what was tried](docs/minecraft-26.md#tried)). Owner's look open.
  - [x] Version cards on Home, approved and built on 2026-12-29: the bird flies over pines for 1.8.9 and over cherry trees for 26.4.1.
  - [x] Plugins for what 57 SkyBlock mods do, each thing once, in five waves (2026-12-29): [what is built and what isn't](docs/skyblock.md). Nothing plays for the player, and solvers start off.
  - [x] [Hypixel](docs/hypixel.md) in Sparrow's look: Home, lobby, item shop, Bed Wars, SkyWars, Duels, the end of a game and a recorder for menus. In 26.4.1 and 1.8.9 (2026-12-30, [what was tried](docs/hypixel.md#tried)).
  - [ ] Hypixel: corrected on 2026-12-30 from three videos of the owner's games ([what they showed](docs/hypixel.md#on-the-real-server)). A fourth showed the corrections working in SkyWars. Play again? and Kit Selector are pages since then, not seen on Hypixel yet. Still to be seen there: a won SkyWars or Bed Wars, The Bridge, upgrades and 26.4.1. More pages need Remember menus on this computer. Ask Hypixel before a release.
  - [x] [Online Play](server/online/README.md): server, sign-in through Mojang, looks, emotes, friends, parties and Delete everything, tried on one computer (2026-12-30, [what was tried](docs/minecraft-26.md#tried)). No build has an address, so it shows nowhere.
  - [x] The privacy promises say what Online Play keeps (README, PRIVACY.md, the launcher). The owner approved the text on 2026-12-31.
  - [x] The [store's cosmetics](docs/minecraft-26.md#the-stores-cosmetics) in the game, and [menu pets](docs/real-game.md#menu-pets) also in 1.8.9 and the launcher. Tried on one computer (2026-12-31).
  - [x] The store and the server for Online Play know each other (2026-12-31). The server refused a wrong key from the store's code, and took a gift of 14 items with the right one. Not tried: a payment that goes all the way to a game.
  - [x] A [bird by the names](docs/minecraft-26.md#the-bird-by-a-name) of players who are on Sparrow, with a switch (2026-12-31, two made-up players). Needs the real server with two real players.
  - [ ] New words for the privacy page and the promise that nothing is sold. Drafted, and the owner has to approve them.
  - [ ] Online Play in public: the owner asks the attorney about children, who is named as responsible and requests for deletion without the game. Until then only private test builds have the address.
  - [ ] Player profiles need Sparrow's own server: a key from Hypixel and an account to run server/profiles, both from the owner.
- [x] wgpu 31 in the client (2026-12-28). Open: the private port still has wgpu 30, and the build on Mac and Linux wasn't run since.

## Still open

- [ ] [Launcher](docs/themes.md): review in a real window, macOS runs.
- [ ] [Shader packs and renderer](docs/shaders.md): other graphics cards, a complete third-party LabPBR pack, creature reflections outside the picture, review.
- [ ] [Interface editor](docs/themes.md#edit-it-on-screen): use in a real window, review.
- [ ] [Sparrow in the original game](docs/real-game.md): real servers, opening to the network, complex resource packs, long sessions, Linux picture sharing, review.
- [ ] [Quick menu](docs/themes.md#the-quick-menu): review and the owner's opinion.
- [ ] [Plugin sources](docs/plugins.md#sources): a source published online, review.
- [ ] Comparison suite and broad hardware checks for the [performance goals](docs/benchmarks.md).
- [ ] The private Rust port. Its state is in `PORT_TRACKER.md` in its own folder, `../minecraft-1.8.9-rust/rust-port`.
- [ ] Sparrow in the game on a Mac. It draws with Metal since 2026-12-27 and works on GitHub's Mac ([what was tried](docs/real-game.md#on-a-mac)). The owner plays on an M3 MacBook Air since 2026-12-26. Since 2026-12-26 the game runs there without Rosetta. Still open: the owner wants 400 frames a second with Competitive and 300 with Classic, which needs a recording from that Mac with this version, and Enhanced ran at only 26.
- [ ] [Packages](docs/shipping.md#signing): handing the package to the Microsoft Store and its approval, and the first tagged release. The Store's name, Sparrow Client, is reserved, and Discord's app is set up, since 2026-12-26. Apple's certificate and the key for updates are set up since 2026-12-25.
- [ ] Clean installs on every platform and a full audit before shipping.

The ledger and checkpoints up to 2026-12-18 covered the first client, Studio and HTML walkthrough, which are gone. They are in git: `git show 50265fe:TODO.md`.
