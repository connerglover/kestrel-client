# Sparrow in the original game

The launcher's **Minecraft 1.8.9** build is Mojang's own game with Sparrow added. It is the place to try menus, HUD, plugins and themes before they reach the private Rust game. Both use the same crates, so nothing is written twice.

## How it works

1. `crates/stock` downloads the game, its libraries, sounds and Java 8 from Mojang into the launcher's `minecraft` folder. Every file has a known SHA-1 and size, and the version list itself is pinned. Matching files from another launcher on the computer are copied instead of downloaded. For Apple's processors, Java and the window library come from [elsewhere](#on-a-mac).
2. The game starts with Sparrow's add-on (`mod/`). As some of the game's classes load, the add-on inserts a few calls into them, listed in `mod/src/kestrel/Agent.java`. The files on disk stay as Mojang made them.
3. The add-on loads `crates/bridge`, which opens Vulkan on the same graphics card, or Metal on a Mac. The game's OpenGL picture and Sparrow's drawing share graphics memory, so nothing is copied through the processor.

If any part fails, Sparrow turns itself off, writes the reason to the log and the plain game carries on.

## What works

Every screen of Minecraft that you can reach while playing is Sparrow's: the main menu, worlds, world creation with flat and customized worlds, servers, settings, pause, death, loading, connecting, inventories and every block with items, trading, chat, signs, command blocks, books, achievements, statistics, credits and the list of players. The HUD, 82 [plugins](plugins.md) and themes work too. The demo's screens are left out, since Sparrow never starts the demo.

Minecraft's own screen stays open underneath for the ones that need its rules. `Views.java` and `Boxes.java` tell the theme what it holds and pass clicks and keys on, so items move exactly as they do in Minecraft. `Plugins.java` tells plugins about the game and carries out what they change.

`mod/src/kestrel/News.java` tells the menu about the game as JSON. The menu answers with requests, which `Requests.java` carries out with the game's own calls. The menu itself is in `crates/overlay` and `themes/kestrel/game.kui`.

Settings, plugins and profiles are in one window. Right Shift opens a quick menu with a search over all of it. The HUD page also opens the HUD arranger and the interface editor, and Ctrl+E edits the page that is open. Changes are saved as `hud.kui` and `game.kui` in the theme's folder if it has those files, and otherwise in the [profile's folder](#profiles). A changed HUD or menu keeps working when Sparrow's own changes: what is new in it is added to the player's copy (`crates/overlay/src/merge.rs`).

Sparrow draws the whole HUD: hotbar, hearts, armor, food, air, experience, item names, titles, boss health, scoreboard, chat, player list, the F3 screen with its frame graph and where the time goes, and the menu of spectators. Each is a plugin in the group Game HUD, so it can be turned off, resized, moved and restyled. `Parts.java` tells the theme what Minecraft would show. The [theme of the HUD](themes.md#the-theme-of-the-hud) is Sparrow, Classic, Minecraft or one the player makes. Minecraft uses the pictures and letters of the resource pack. The shades of a worn pumpkin, a portal and sleep are part of the HUD too, under everything else. Minecraft still draws its crosshair unless the crosshair plugin is on. Tried on 2026-12-25 in the Sparrow look only: each of the three in a world of the player's own.

At 854 x 480 and 1005 x 667 the Minecraft look had the same pixels as Minecraft's own HUD, apart from things that move in between, for the hotbar, hearts, absorption, armor, food, air, experience, boss bar, titles, scoreboard, a list of 24 players and chat. Not compared: the health of a mount, a horse's jump, the message above the hotbar, hearts in the player list and unusual resource packs. The second line of a long chat message lacks Minecraft's one space at its start. That was before the HUD got themes on 2026-12-24, and the pixels weren't compared again since. In one scene there were about 640 frames per second with the hotbar alone and about 600 with everything in survival.

The inventory shows the player with their armor, the armor points, and the key of every empty slot in the hotbar. The note of an item adds what armor protects, how much food fills and how many uses are left. Items that a server describes itself keep only its words. In the player's own worlds, chests, dispensers and hoppers have Sort and Take all, which use the game's own clicks. Tried on 2026-12-24 in the test game: moving, sorting and taking items and opening the inventory again after it, creative search, taking from the list and all three layouts, at 1280 x 720 and in part at 854 x 480 and 2560 x 1440, and a chest of another test game, which has neither button. Not tried: a server on a real network.

Crafting tables and brewing stands list what the player's items make. In the player's own worlds a click lays the items in, another click adds one more, and choosing a trade puts the payment in. All of it uses the game's own clicks. On servers the lists only show. Recipes the game works out itself, such as dyeing armor and fireworks, aren't listed, and the small grid in the inventory has no list. Furnaces, anvils, enchanting tables and beacons say what is missing. Horses show health, speed and jump. Chat, signs, books, command blocks, the link question and the credits have their new layout too. Tried on 2026-12-24 in the test game at 1280 x 720: laying, swapping and searching recipes, brewing, enchantment offers, naming and repairing, beacon powers, trading, a horse and a donkey with a chest, Take all with a full inventory, writing and signing a book, and chat with names, mentions, links and search. Most were also looked at in a window of 854 x 480, and crafting at 2560 x 1440. In a second test game that had joined the first, the recipe list showed and a click moved nothing. Not tried: a server on a real network, and names in chat formats that servers make themselves.

The creative inventory shows items and the player's own slots beside each other, only the items, or only the inventory. Resource packs and worlds can be dropped on the game's window.

Deleting a world moves it to `deleted worlds` in the game's folder, with the date in `kestrel-deleted.txt`. After 30 days it is removed when the list of worlds opens. Worlds deleted before 2026-12-26 have no date, so their 30 days start when Sparrow sees them. A box in the delete window removes a world at once. Favorites and the time on each server are in `kestrel-places.json`, and the time in a world is what Minecraft counted itself. Favorites stay at the top and can't be deleted. All of this was tried on 2026-12-26 except restoring, a server's time and a second player's statistics. Backups are zip files in `backups`. A picture of a world is saved in its folder as `kestrel.jpg` when the pause menu opens.

Tried on 2026-12-24 in the test game: every settings page, also from the main menu, the quick menu, all three HUD themes at 1280 x 720 and 1920 x 1080, a theme with another font, settings of one plugin, and an older layout with moved parts, which kept its places at 720p, 1080p and 1440p. Plugin looks from before became themes. Not tried: the familiar menus with the new window, and giving one plugin another theme by hand.

Not tried yet in these menus: joining a real server, checking whether servers answer, opening a world to the network and the buttons that open folders.

Every [shader](shaders.md) works in the Overworld, the Nether, the End and under water. A profile from before there were five shaders moves to the closest one, and `kestrel-options.before-shaders.json` keeps the file as it was. Settings that the new shader doesn't have are only in that copy.

## Linux

Sparrow draws in the original game on Linux since 2026-12-25. Pictures are shared as files instead of Windows handles. Drivers without `GL_EXT_semaphore_fd`, such as Mesa's software one, get no signals, so each side waits until the other is done. That costs speed.

LWJGL needs `xrandr`. Building needs `pkg-config`, `libgl-dev`, `libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev` and a Java development kit.

Tried on 2026-12-25 on Ubuntu 24.04 with Mesa's software driver and a hidden screen: starting, making a world, HUD, menu and settings. Not tried: a graphics card, Wayland and sound. Missing there: dropping files on the window.

- The media player and quiet music ask every player that speaks MPRIS. Tried with VLC on a test bus: title, artist, cover, pause, volume and jumping. Covers on the internet, such as Spotify's, aren't fetched.
- The sign-in stays in the desktop's keyring, which GNOME and KDE offer as the Secret Service. The files beside it only say so. Without a keyring it lasts until the launcher closes. Tried with made-up accounts and GNOME's keyring, not with KDE's and not with one that asks for its password.
- The graphics card's load, heat and memory come from the files of AMD's driver or NVIDIA's own library. Tested with made-up files only.

## The start screen

The game shows Sparrow's logo while it loads, and fades into the menu in 0.3 s. `Start.java` draws it in place of Mojang's, and again when the window changes between a window and fullscreen. The launcher keeps its animated start, from `crates/interface/src/flight/start.rs`.

Tried on 2026-12-24 with a test game filmed from outside, in a window. The new window is white for a moment before the logo, and Windows waited at most 174 ms for an answer. Not tried with the still logo: a start in fullscreen, a really slow computer and large resource packs.

Leaving fullscreen gives the window back its border and the size it had before. Until 2026-12-24 it couldn't be resized afterwards, because LWJGL makes the new window without one. Checked through Windows with a 1280 x 720 window that went to 2560 x 1440 and back.

## The main menu

The main menu is the place where the player stopped playing, drawn by the game's own renderer with the look they chose. Their character stands there, follows the pointer with their head and carries a kestrel. Continue flies into their eyes and opens the world. Cards and the arrow keys fly to the other places played last. Without any place yet, the launcher's flight is behind it.

| File | Does |
| --- | --- |
| `Stage.java` | Keeps a stand-in world for the menu, moves the camera and puts the game's real world, player and controls back after each picture |
| `Place.java` | Reads a place from a world's saved files without opening the world, or from `kestrel places` for a server. Leaving a server saves what was around the player there, with a picture |
| `Bird.java` | The kestrel |
| `Portal.java` | A Nether portal over the window: on the way to a server, between a server's worlds, and through a portal or into the End anywhere. It holds until the next world can be seen, for at most 1.2 s after the game has loaded it |
| `Sounds.java` | Makes every sound of the menu itself: clicks, wind, crickets, rain, caves and fire. There is no music |
| `Skin.java` | Finds a skin by username and lets the player try it on. Skins come from Mojang only, and the well-known players' skins are kept for a week |

The camera never stands in a block. It turns the player to where there is room, and near a block it moves toward them. Plants and leaves between the camera and the player go too. Without enough room, as in a shaft or a small house, `Stage.java` cuts a hole into the menu's copy of the place, up to the player. The real world isn't touched, and its picture in the list is made before that. Tried on 2026-12-24 at the bottom of a shaft one block wide, in a 5 x 5 house, inside solid leaves and in tall grass, after leaving a world. The settings and skin pages were tried in the house. Not tried: under water, and the same places after a fresh start of the game.

### Accounts in the main menu

The button with the player's name opens skins on the left, the player in the middle and accounts on the right. A click switches, and **Add an account** opens Microsoft's page in the browser. These are the launcher's own accounts in the same encrypted file, so a change on one side shows on the other. Signing out is only in the launcher.

`crates/bridge/src/accounts.rs` reads them, renews a session that is about to end and saves who plays. Themes and plugins see only names and faces. `Skin.java` puts the new session into the game, which happens only while no world is open. A profile that always plays as somebody else follows the switch, as in the launcher.

Tried on 2026-12-25 in the test game with two made-up accounts: switching, trying on a skin afterwards, opening a world and coming back, at 1280 x 720, 854 x 480 and 2560 x 1440. Tests cover the shared file, a renewal without a connection and an account that was signed out meanwhile. Not tried: real accounts, adding one from the game, and joining a server after a switch.

### Skins, sounds and the camera

**Wear it** sends the skin to Mojang for a signed-in player, and otherwise keeps it for this menu. The settings page Main menu has the time of day, sounds, their volume and the [menu pet](#menu-pets). Reduced motion replaces flights with a fade.

Tried on 2026-12-24 in the test game with its approved layout: a first start without worlds, two worlds and two servers, flying to another place, the worlds and servers pages, a deleted world and Undo, adding a server with a wrong address, editing one, an address that isn't in the list, an unreachable server, superflat and customized worlds up to the Create button, skins and the quit question, at 1280 x 720, 854 x 480 and 2560 x 1440. The familiar main menu and reduced motion too. Not tried: a server on a real network, and wearing a skin with an account.

Tried in the real game with test worlds: leaving a world, starting the game with worlds already there, flights, day, night, rain, a cave, the Nether, a place saved as if from a server, a refused connection, Original, Competitive and Cinematic looks, 854 x 480, familiar menus, reduced motion, and finding, trying on and wearing a skin without an account. In one place the menu took 8.3 ms per frame, and 10.1 ms in the slowest 1%.

After quitting, the list of worlds and everything done to a world wait until Minecraft has finished saving. Until 2026-12-23 they started as the last save began, which could make Minecraft lose that save of `level.dat`. Minecraft itself can also lose a chunk when the player quits within seconds of pausing, because it closes the region files while it still writes. Its own quit button does the same.

Not tried: wearing a skin with a signed-in account, choosing a skin file by hand, and real servers. The sounds were checked as waveforms, not by ear. OpenGL reports one error (1282) in a single frame when connecting or loading from this menu. Nothing wrong was visible, and the cause isn't known.

### Menu pets

A menu pet from the store takes the bird's place: on the main menu of both versions and in the launcher. Settings, Menus, Main menu, Menu pet offers the bird, the pets that belong to the player, and Nobody. What belongs to them is a list of names in `cosmetics.json` in Sparrow's data folder. Only Online Play writes it, in 26.4.1, so 1.8.9 and the launcher read it when they start. `crates/store/looks/cosmetics.json` has every model.

Tried on 2026-12-31 in the test game with a made-up list: all 14 pets, Nobody and the bird, and the choice in Settings with its search. The launcher was seen with one pet.

The whole Main menu group (time of day, sounds, volume, pet) had never shown in the settings of 1.8.9, because the menu hides what the game doesn't report. A test now names every setting that nobody could see.

Once in about 20 starts, the test game said "Sparrow is off. Invalid Value". LWJGL throws an older error of the sound library at whoever asks it next, and Sparrow's list of sound devices asked. That error is now cleared and caught. It wasn't reproduced, so the cause is read from LWJGL's code.

## Worlds and servers

One page has both. Each is a box with the picture of where the player stopped, and the chosen one opens beside them. The search on the servers' side also takes a whole address. A server's picture is made when the player pauses or leaves, so one that was never joined shows its icon.

Playing a world other than the one on show flies away from here first, and then shows that world's own picture. Before 2026-12-23 the picture of the world played last could show while a server loaded.

Tried on 2026-12-23 with two test games on one computer: joining from the page, moving to another world of that server, a server that doesn't answer, and 1280 x 720. Not tried: networks with several servers behind one address, a server's resource pack during the portal, and a server with an icon of its own.

### Loading and lost connection

`Way.java` follows the way into a world, to a server, between places and out again. `Lost.java` finds out why a connection ended. On the way the picture is dark, and the kestrel's lantern lights as much of it as is done. Where nobody knows how much is left, nothing pretends to.

The player's own worlds mostly open and close in less than a second, and then none of that shows. The menu's last picture stays until the land is built and fades into the game. On the way out the camera starts back as soon as the world is saved. Only after 0.9 s do the dark, the lantern and the words come (`PATIENCE` in `Way.java`).

Tried on 2026-12-27 in the test game at 854 x 480, looking at every picture: opening the world on show and another one, and leaving, with Competitive and Enhanced 2, and the slow way with the wait set to 0.06 s. Not tried: a world that really takes long, fullscreen, and a Mac. In a cave the place still jumps a little, because the menu cuts room for its camera.

- When a server says nothing for 3 seconds, the HUD says so.
- After a lost connection Sparrow asks that server every five seconds whether it answers again, like the server list does. Whether the computer is online is a name lookup of Mojang's session server.
- A world that can't be read isn't opened. If Sparrow has a backup, it offers that one. The damaged world stays, with "(damaged)" after its name.
- Minecraft forgets which server it was when that server sends the player out, never moves the bar of a pack's download, and can't take its first server pack because a folder is missing. Sparrow fills these in.

Tried on 2026-12-24 with two test games on one computer: opening, making and leaving a world, the End, joining, a server that stood still for seven seconds, being sent out with colors and a link, joining again, a server that isn't there, a wrong address and the right one from the list, a server's pack once and always, a damaged world and its backup, at 1280 x 720, 854 x 480 and 2560 x 1440. Not tried: a server on a real network, a computer without internet, an expired sign-in, and a server of another version. Signing in again only works in the launcher, and a corrected address isn't saved to the list.

The pause menu blurs the game behind it, and the HUD stays away until it closes. Settings leave both clear, so that changes can be seen. This world, or Server, opens beside the menu, in the widgets' place.

The death screen says what happened, the score and where the player's things are. One button keeps that place in the notes, where the compass can show it. In a Hardcore world it offers to leave or delete the world instead.

Tried on 2026-12-24 in the test game with its approved layout: a world and a world of another test game as the server, This world, Server and its choice about resource packs, the profile list, every widget added, one removed and brought back, dying, keeping the place, respawning, dying in Hardcore and leaving, the quick menu, and the familiar menus with reduced motion. At 1280 x 720, the pause menu also at 854 x 480 and 2560 x 1440. Not tried: a server on a real network, a failed save, a world opened to the network, and deleting a Hardcore world from there.

## Widgets in the pause menu

The main menu has widgets too since 2026-12-25, with a list of their own: a clock and the media player at first. Notes, the place and plugins' widgets need an open world, so they are only in the pause menu. Tried at 1280 x 720, 854 x 480 and 2560 x 1440: showing them and opening Edit widgets. Moving, removing and adding there were only tried by a test.

Media player, clock, this session and computer show at first. Edit widgets moves them, changes their size, removes them (with Undo), and adds notes, a timer, the latest screenshots, where the player is and widgets from plugins. Each profile keeps its own.

The media player uses what Windows knows about the apps that play something: the title and picture, the place in the song, and the volume of that app alone. It looks only while the menu shows it. Nothing about it is saved.

Since 2026-12-27 it and Now playing on the HUD follow the app that plays. An app that starts is shown, and four seconds after it stops they go to another one that still plays. Clicking an app's name shows that app until another one starts, or until it has played and stopped. The rule has a test. Tried on Windows with two silent players made for the test next to a real one; the Linux part is not compiled or tried yet.

Tried on 2026-12-23 in the real game at 854 x 480, 1280 x 720 and 1920 x 1080: everything above, a plugin with a button, and a timer that ended while playing. The media player was tried with a small player made for the test. Not tried: Spotify, browsers, shuffle and repeat, and two apps at once. An app that doesn't allow something has that button greyed out. The familiar menus and windows narrower than 620 have no widgets.

On 2026-12-25 four more came: the next achievement, today's PvP, the settings with a star, and the places marked in the notes. The first two and the last were only seen empty or with a new world's first goal.

## Settings and the journal

Settings are one window with a list of pages. The journal is its other half: progress, screenshots, notes and PvP stats. This world, or Server, is a panel of the pause menu instead. A profile's other buttons, its backups and the rules for switching are folded away until they are needed. Packs show their own picture.

Tried on 2026-12-24 in the test game with made-up packs, screenshots and match results: Speed simple and detailed, making a profile and the buttons of two, the rules, using a pack, achievements and statistics of a new world, a screenshot in large, an empty note, and PvP stats of a week. At 1280 x 720, Profiles and PvP stats also at 854 x 480. Switching, deleting and restoring a profile, marking and copying a place, and going from one screenshot to the next were pressed by tests, not in the game. Not tried: many large packs.

### Progress

The page Progress in the menu has what Minecraft counts. Achievements show as a tree that can be dragged, with what comes before each one, and Exploring lists the biomes that are left. Statistics has the travelled ways, every item and block with how often it was mined, crafted, used and worn out, and every creature. `Records.java` collects it from the game, which asks the server. A plugin called Statistics keeps up to eight of the numbers on the HUD.

Tried on 2026-12-26 in a world of one's own whose counts were written into its file: the tree, details, the search, all four lists, sorting, a number on the HUD and 6 of 36 biomes. Not tried: a real server. Biomes only show in one's own worlds, since a server doesn't tell. A number on the HUD is 0 until the server answers for the first time.

### Replays

Built 2026-12-25 without a preview, so the owner's look is open. The plugin Replays records what the game hears from a server, and the player's own place, turns, items and swings beside it, since servers don't send those back. A replay is one file in the folder `replays` and grows as it goes, so a crash leaves what was there until 5 seconds before. Watching one gives these messages back to the game, which believes it is a spectator. Nothing is ever sent, and stats, notes and the last place in the main menu stay out of it.

The camera can fly along a path: K, or a button in the bar, keeps where it is at that moment, and it moves in a curve through all of them. The path is kept beside the replay. A video goes along the path, or from here to the end through whatever the camera shows. `Film.java` writes it as an AVI file with a JPEG for each of 60 pictures a second, in the size of the window, so nothing else has to be installed. Time passes by its pictures, so a slow computer only takes longer. Every 1.9 GB another file starts. It has no sound.

Videos tried on 2026-12-25 in the test game at 854 by 480: a path of two views, one through the player's eyes, stopping early, and the change to a second file with a small limit. FFmpeg read all of them, 256 pictures for 4.3 seconds, and all but one differed from the one before. Not tried: a path with more views, large windows, a full disk, a window that changes its size, shaders, and other video programs.

Deaths, wins, defeats and clips stand in a small file beside the replay, with the time of each. The bar shows them as marks and in the list Moments, and the Journal goes to the last death or clip. It starts 10 seconds before, or 30 for a clip, and a video saved from a clip ends where the clip ends. Replays with a clip aren't deleted for new ones. `stats.rs` finds the moments: a title or message that says "You died", the player's health, and titles or "Want to play again?" for results. A server's message that ends with "by" or "while escaping" and the player's name is a kill, unless it is about a party or guild. If the player was out first and the team still wins, the defeat becomes a win. The last 500 matches are in `matches.json`. A match begins with the server's countdown or another world.

Tried on 2026-12-27 in one's own world with messages made for it: two kills, a defeat that became a win, the key for another match, a clip and its video of 24 seconds, and going to a death. The words were taken from public code about Hypixel. Never tried on Hypixel or any other server.

A replay doesn't have the recording player's own steps and digging sounds, their hands and screens, or a server's resource pack. Going back starts over from the beginning, so it takes longer in a long one.

Tried in the test game: 20 to 30 seconds of one's own world with creatures, a death, coming back and the Nether, and a second game on this computer that joined over the network, with both players in the replay. Watching, pausing, jumping both ways, speeds, following by the menu and by a click, letting go by sneaking, and the keys. A test wrote 1.6 MB for 22 seconds, nearly all of it the land at the start. Not tried: a real server, a long match, a network of servers, riding, and a slow disk.

### Controls, Graphics and Crosshair

Built 2026-12-25 from the owner's examples, Keybind Atlas and The Division. The owner asked not to be waited for, so there was no preview on this computer, and their look is open.

- **Controls** shows the whole keyboard and the mouse, with what each key does written on it. A yellow edge means that a key does more than one thing. The groups above light up only their keys. A key that is chosen lists what it does, with a way to take that off or put something else there. Keys of plugins that are on are there too. The list by name is folded below. On a small window the keys only show their letters.
- **Graphics** stands at the left, with the world or the main menu's scene live beside it and without the HUD. **Side by side** splits that scene: how it was before the first change on the left, how it is now on the right. The line can be dragged. The older half is a still picture, so a moving creature can be in two places.
- **Crosshair** has a page of its own, with the crosshair four times as large in front of sky, stone and wood. Changing anything there turns the crosshair on. On 2026-12-25 the owner found that its size did nothing: the preview changed while the crosshair was off, and the shapes Minecraft and Drawn ignored it. Tried in the test game at 1280 x 720 by moving the slider, with all seven shapes at three or four sizes. A drawing can't get smaller than one pixel for each point, though the preview does. Gap and thickness still don't change the shape Minecraft.

**Smooth crosshairs.** On 2026-12-26 the owner found the ready-made crosshairs too pixelated. Drawings are lines, circles and arcs now (`crates/plugins/src/sketch.rs`), and `Reticle.java` draws them, and the shapes Dot, Circle and Arrow, with smooth edges for exactly the pixels they cover. Straight lines stay on whole pixels, so they are as sharp as before. There are 20 to begin with instead of 12. Someone who used one of the old 12 gets the smooth one. Other older drawings keep their points until the player presses "Make it smooth", and new ones can't be made of points anymore. Tried in the test game at 854 x 480 and 1600 x 900: all 20, the shapes, outline, inverting, visibility, spreading, and drawing, removing and taking back with the mouse. Not tried: other graphics cards, a window at 4K, and how it looks to the owner.

**Black or white.** The owner found that an inverted crosshair turns gray on stone. The setting "Black or white" (`Reticle.contrast`) copies the middle of the picture and lets the graphics card decide for every pixel, by the eight by eight pixels around it. White goes up to a brightness of 0.3 instead of the even point of 0.179, because sunlit stone is about that bright and got specks of both. The outline is the opposite. A color for a player, a creature or low health comes first. If the graphics driver refuses the program, the crosshair is white. Tried on stone, coal, quartz, planks, obsidian, dirt, snow, netherrack, red wool, leaves, and black and white stripes.

**Even outlines.** The owner saw an outline of two pixels on the right and one on the left. At an odd interface size, edges fell on half pixels. Everything straight is now placed in whole pixels. Minecraft's own shape was also drawn at half its size as soon as any setting changed, and now keeps it. Compared side by side at 854 x 480 and 1600 x 900.

**Transitions.** On 2026-12-26 the owner asked for an animation on every transition, such as the settings window moving left for Graphics. `flow` in `crates/interface/src/ui.rs` does it for whole screens, so new pages have it by themselves ([themes.md](themes.md)). It is on in the launcher and in every menu of the game, for 200 ms. Bags, chests, signs and the chat still open at once, and so do the parts of the main menu that already have flights and light of their own. Tried slowed down: HUD to Graphics and back, folding a section, the launcher's pages, and its search. Not tried: how it feels at full speed on a real graphics card.

**Sounds in the launcher.** `apps/launcher/src/sounds.rs` makes the same clicks as the game's menu, and a short chord for Play. They only play while the window is in front, and Settings, General has a switch. Without a sound card it stays silent. Tried on Linux with a recorded sound card: pointing, pressing and going back had the right notes. Not tried: by ear, on Windows and on a Mac.

Tried in the test game at 1918 x 1055: every page, a comparison of Competitive with Fantasy in the main menu, and moving Attack to H and seeing it there. Not tried: the comparison in an open world, dragging the line with a real mouse, a German or French keyboard (the letters are those of an American one) and languages with long names.

### Every setting of every plugin

On 2026-12-26 the owner asked for every plugin to be made sure of, because the first setting they had tried was broken. `every_choice_of_every_setting_does_something` in `crates/plugins/tests/shipped.rs` now plays a made-up game to all 82 plugins and fails when a choice or an end of a slider changes nothing. `every_change_reaches_the_game` checks that the add-on or the host uses everything a plugin can change. Then nearly every setting was photographed in the test game, off-screen and muted. These were broken:

- Changing a setting of a plugin that is off did nothing to see. It now turns the plugin on, except for those that write to the chat, Discord, replays and looking around.
- With the HUD hidden by F1, every plugin stood still: zoom, looking around and toggle sprint too. The same happened with F3 under a theme that keeps Minecraft's HUD.
- The crosshair didn't close in while a bow was drawn, couldn't be seen at the lowest visibility, and Minecraft's own shape ignored "Show in third person".
- Picked up items stopped with "It took too long" when the whole inventory changed at once.
- The player list left the middle at any other scale, and half of it left the window at the largest. Long titles were cut off. They get smaller now.
- Clicks per second showed the left side with both turned off. Reach counted hits from before it was turned on.
- Settings that do nothing until another one changes are hidden until then, such as the gap of a crosshair that is a dot (`needs` in [plugins](plugins.md)).

Later that day the owner asked for the rest to be tried, and for one way of writing numbers. Every readout is now a name, a number and a unit, each apart, with the same two switches, Name and Unit. FPS used to be the name of one and ms part of the number of another. Settings from before are carried over. `numbers_names_and_units_are_told_apart` keeps it that way. It was photographed in Sparrow's and Minecraft's look, with the name before and after.

Tried then and working: all 16 sound sliders, measured in the recorded sound (0% silent, 50% about half, 200% about double); now playing, also paused, with a stand-in for a music player; Discord with a stand-in for its app; ping, server address, invitations, good game and quick messages between two test games on this machine; replays; your own picture; the WorldEdit outline; notifications; item cooldowns; and the black sky below sea level.

Not tried: the real Discord app and naming a server there, tips on Hypixel, a ping above 0, the notification about a plugin that stopped, and the graphics card readout, since the test machine has no card. The search still finds hidden settings. One test game crashed inside Java's memory cleaner after one second, before the game had started. It didn't happen again, and this machine's memory is faulty.

## The mouse

**Up and down speed** in the settings page Controls changes looking up and down next to left and right. **Raw mouse input** reads the mouse through Windows' raw input, without the pointer speed and acceleration set there. It is off at first and only shows on Windows. A tablet or remote desktop, which says where it is instead of how far it moved, keeps Minecraft's way.

Tried on 2026-12-25: the up and down speed in the test game on Linux, where 200% moved exactly twice as far. Raw input was tried with a window of its own and made-up movements under Wine (`how_far` in `drops.rs`), not in the game or with a real mouse.

## Accessibility

Built 2026-12-25. The settings page Accessibility has text size, less motion, color help and reading aloud.

- **The launcher and screen readers.** The launcher tells Windows, macOS and Linux what is on the screen through AccessKit: names, roles, places, what is on and where the focus is. A screen reader can press, move and type. Tried on a real accessibility bus on Linux: the names were right and a click from outside opened Settings. Not tried: Narrator, NVDA, VoiceOver and Orca themselves.
- **The game reads aloud.** Minecraft's window can't talk to screen readers, so Sparrow speaks through Windows' voice, `spd-say` on Linux or `say` on a Mac. It reads what the pointer or the keyboard reaches in menus, and chat. Tried with a stand-in for `spd-say` that wrote down every line in order. Nobody has listened to it, and Windows' voice hasn't been tried.
- **Arrow keys** move between controls in every menu of Sparrow's, in the launcher too. Minecraft's few remaining screens of its own only follow the pointer.
- **Color help** shifts the colors that someone with weak red, green or blue vision mixes up, over the whole picture, menus included. Screenshots keep the real colors. Tried with the kind for weak green vision, the other two only in the calculation.
- **Controllers** work without other programs, through SDL (`pad.rs`, `pad/device.rs`, `Pad.java`). In a world the sticks walk and look, and up to 22 buttons each do one of the game's actions or press any key of the game or of a plugin. The button under the cross opens a radial menu with eight more. In menus the left stick moves the pointer and jumps to the nearest slot, A clicks, B goes back and the cross moves between controls. In containers X takes half, Y moves a stack over, the right trigger drops, and LB and RB sort and take everything where that is allowed. A guide in the lower corners says what the buttons do right now, and a keyboard opens for text fields. The buttons press the game's own keys, so a server sees nothing that a keyboard can't do.
  Tried in the game on 2026-12-26 with a made-up Xbox controller on Linux: walking, turning, items, jumping into menus, the guide in front of blocks and a chest, the radial menu, a button for a hotbar slot, one for a screenshot, typing in the chat, slots, opening and closing a chest, and the settings page lighting up what is pressed. Vibration, motion and extra buttons were only tried with SDL's own made-up controller in tests, and flick stick in a calculation. Not tried: a real controller, how the vibration and motion feel, the battery, PlayStation and Nintendo controllers, Windows and Mac.

## Languages

Built 2026-12-25. The launcher and Sparrow's menus speak English, German, Spanish, French and Brazilian Portuguese. The launcher has its own choice under General in its settings. In the game Sparrow follows the language chosen in Minecraft. English stays for every other one.

Everything is written in English and looked up right before it is drawn (`crates/interface/src/words.rs`), so themes keep working unchanged and one that brings its own words can use any that are known. Each language is a plain file in `crates/interface/src/words`: English, a tab and the translation, with `{}` for what changes. `python -B tools/phrases.py de` lists what German is missing. Whatever is missing shows in English. Sentences, lists and dates are put together from their parts. The search in the game and the one among plugins find both the player's language and English.

Names of worlds, servers, songs and places, chat, books and signs stay as they were written. A profile called like a word of the interface, such as Default, is translated. A machine made the translations and nobody who speaks these languages has read them. Still English: the HUD, the editor of themes and the HUD, plugins from others, and what the game reads aloud for sliders..

Tried on 2026-12-25: the launcher's five pages in German, the settings also at 720 by 480. In the test game the pause menu, main menu and four settings pages in German, and the graphics page in the other three, changed while the game ran. Later the same day also a date in the pause menu, a search among plugins and what a plugin can do, in German. The other screens weren't looked at.

## Profiles

Each profile has a folder, `profiles/<id>` in Sparrow's data folder:

| File | Holds |
| --- | --- |
| `profile.json` | The launcher's theme and tone, and which account the profile plays as. Never a sign-in |
| `kestrel-options.json` | Sparrow's settings and look |
| `options.txt` | The profile's lines of Minecraft's options |
| `hud.kui` `game.kui` | The HUD and menus, once the player changed them |

Plugin choices for all profiles are in `plugins.json`. Worlds, packs, screenshots and servers are shared.

Minecraft only reads `minecraft/game/options.txt`. Before a game starts, the launcher takes the last profile's lines out of it and puts in those of the profile that starts. `kestrel-profile` beside it names the profile it holds. Everything belongs to the profile except the language, last server, difficulty for new worlds, window size overrides, buffer and network switches, snooper, Realms and stream settings. The list is in `crates/store/src/minecraft.rs`.

`backups` has a folder for each backup, with a checksum for every file. Restoring checks them all first and backs up how the profile is now. The first start with profiles copies the old files to `backups/before-profiles-<time>` before it changes anything. The old `hud.kui`, `game.kui` and `minecraft/game/kestrel-options.json` stay where they were, but are no longer read.

While the game runs, `Life.java` keeps `game.lock` locked, and it writes there when the game closes the normal way. A launcher that was closed meanwhile can then tell a crash. `last-game.json` has the profile and the plugins that last worked. Starting without plugins passes `safe` in `launch.json` and leaves the player's choices alone.

The launcher's profile page and Settings, Profiles have everything that can be done with a profile. In the game, Profiles in the pause menu switches, adds, renames, deletes, backs up and restores. Switching there saves Minecraft's options, puts in the other profile's lines and has the game read them again. The look, HUD, theme and plugins follow at once. The account follows the next time the game starts.

A theme that brings its own `hud.kui` or `game.kui` keeps the changes to them, so profiles with that theme share those.

## First setup, import and files

A new player gets a setup with five steps: things from another launcher, HUD, world, controls and account. Sparrow's HUD is chosen already. So is the Enhanced shader on a computer with its own graphics card, and Classic on others. It shows when Sparrow's folder has no settings from before. Settings, General has a button to go through it again. Settings, Theme in the launcher and Theme in the game change between Sparrow's own menus and **Familiar** ones. Those are arranged like Minecraft's and leave the inventories and the open chat to Minecraft.

The suggested speed settings come from the graphics card, display and processor cores and stay on the computer. They set the render distance, frame rate limit and VSync, and are off when an import brought settings.

Import checks which launchers are on the computer, reads only the launcher or folder that the player picks, and never writes there:

| Launcher | Folder it looks in |
| --- | --- |
| Minecraft, Badlion, Feather | `.minecraft` |
| Lunar | `.minecraft`, and `profiles` and `offline` in `.lunarclient` |
| Prism | `PrismLauncher/instances` |
| Modrinth | `ModrinthApp/profiles` or `com.modrinth.theseus/profiles` |
| MultiMC | The player chooses the folder |

It takes settings and keys that 1.8.9 knows, worlds, resource packs and screenshots. Accounts, mods, server lists, worlds from newer versions and resource packs for other versions are left out. Resource packs are copied but not turned on. Nothing is replaced: a second world or pack with the same name gets a number. Files are copied to a temporary folder first, so stopping leaves no half world. Settings go to the profile in use, after a backup.

The Files page lists worlds, screenshots, resource packs, shaders, themes, backups and logs. Deleted files go to the Recycle Bin on Windows, and to `deleted files` in Sparrow's folder on other systems. Worlds, resource packs, profiles and themes can also be dropped on the window.

A shared profile is a `.kprofile` file and a theme a `.ktheme` file. Both are zip files with a checked list of contents. They never hold accounts, server addresses, folders or plugins, only the names of the plugins that are on. `crates/store/src/share.rs` reads them and refuses anything it doesn't expect. A theme has to work before it can be added.

## PvP plugins, notes and chat

Seven plugins are new: frame graph, compass, inventory, graphics card, notifications, held item position, and a crosshair that reacts, which is part of the crosshair plugin now. The rest is part of Sparrow:

- The pause menu has pages for screenshots, notes and PvP stats. Notes belong to a world or server and can mark places, which the compass can show.
- The button beside the chat field searches what arrived since the game started, copies messages and hides them by word or player. Hidden messages are left out of the search too. Messages are not saved, only the words and names to hide.
- Stats count hits on other players, swings near them, reach, combos and results that a server shows as a title. They stay in `stats.json` on this computer.
- Rules pick a profile when you join a server or open a world. A single world can have a rule of its own, which goes before the one for all your worlds. The rules are under Profiles, Switch by itself, in the launcher and in the game. A switch by hand wins until you leave.

Sparrow keeps these in `notes.json`, `stats.json`, `chat.json`, `screenshots.json` and `rules.json` in its data folder. A damaged file is set aside and never overwritten. Deleted screenshots go to the Recycle Bin.

On Hypixel the crosshair doesn't react to players. See [what plugins can see](plugins.md#what-it-can-see).

Tried in the real game with a stand-in for another player and pretended servers. Not tried: real servers and their titles, a graphics card that isn't from NVIDIA, and long chats on a busy server.

On the test computer all seven plugins together added 0 to 0.1 ms to a frame of about 1 ms. In one of about 40 test games the picture froze shortly after a hit and stayed frozen. It did not happen again, so the cause is unknown.

## Speed

**Speed** in the game's settings shows where the time of each frame goes: the frame rate, the slowest 1% and 0.1%, what holds the game back and one step that would help. **Detailed** lists the processor and the graphics card for each part. **Show while playing** puts a small panel in the corner. **Record 60 seconds** keeps every frame, which can be saved as a table in `recordings`. Nothing leaves the computer.

- Every fourth frame is measured on the graphics card, which cost about 0.12 ms for that frame. Times of Minecraft's own part include moments in which the card waits, so only Sparrow's part decides whether the card is the limit.
- While the game still builds terrain, for half a minute or more after joining a world, the page says so and gives no advice.
- **Skip terrain you can't see** leaves out ground hidden behind other ground, with the same idea as Minecraft: from the eye through the sides of each section that are open to each other. For shadows it does the same from the sun. Inside a solid block nothing is left out.
- **Adaptive quality** is off at first. It lowers the detail of shadows, then effects, without changing how bright the world is, and only if allowed the resolution, while the graphics card is too slow for the chosen frame rate. It comes back one step at a time. The settings stay as they were chosen.
- **Recommended for this computer** is in the game and in the launcher, and shows what would change. It makes a backup of the profile first. It never changes Competitive or Classic. A look that was measured to be fast enough stays.

`crates/render/src/clock.rs` times the parts, `crates/bridge/src/speed.rs` gives the advice, `hide.rs` finds hidden terrain and `crates/store/src/machine.rs` has the recommendations.

Tried in the real game on an RTX 5070 Ti. In 28 recorded moments with the cinematic look (caves, a lava room, under water, hills, dusk) pictures with and without hidden terrain were the same, with a largest difference of 7 of 255. In the 18 moments with more than 40 hidden sections it drew 42% fewer triangles, and the middle frame time was 8% lower. Single moments ranged from 32% lower to 11% higher, which is noise as well as gain. At 2560 x 1440 adaptive quality held 136 FPS with an aim of 120 in the photoreal look, and full quality came back at 1280 x 720.

Not tried: a side-by-side session with Lunar, other graphics cards, a card built into the processor and a display with another refresh rate. The refresh rate is that of the main display. Nothing is measured while the HUD is hidden with F1.

### Frames between two pictures of the screen

With Competitive and Classic on 1.8.9, the game draws everything as often as the screen can show it, at least 240 times a second, and after each tick. `Between.java` keeps what OpenGL was told for creatures, the sky, the hand and the HUD. Frames in between use that again with a new camera and terrain drawn from there. `Crowd.java` draws players, armor and held items together, and `Overlay.java` keeps the hand and the HUD as pictures. So looking around is in every frame, but creatures move at most as often as the screen shows a picture, and the HUD changes 60 times a second and after each tick.

Measured on 2026-12-30 on an RTX 5070 Ti at 2560 x 1440 in an offline world made to look like Skywars, with 11 made-up players in view, without a frame limit, in a window on a hidden desktop. Ranges are for looking ahead and to the side:

| | Sparrow | OneClient |
| --- | --- | --- |
| Pictures a second | 8,400 to 9,500 | 7,700 to 7,800 |
| Middle frame | 0.088 to 0.095 ms | 0.127 to 0.128 ms |
| Slowest 1% | 0.8 to 0.9 ms | 0.47 to 0.49 ms |
| From the input to a finished picture, middle | 0.18 to 0.19 ms | about 0.25 ms |

These come from different runs, not back to back, and OneClient's delay from one run while other programs were busy. Sparrow's picture was 1431 high and OneClient's 1440. The delay leaves out the way from the mouse to the game and from the finished picture to the screen. Showing pictures from a thread of its own with Vulkan was tried and removed: 7,800 to 8,000 a second and 1.2 ms.

Tried again on 2026-12-30 after this came together with the work for 26.4.1, in a new offline world with 11 made-up players: Competitive, Classic and Enhanced, turning, a player who is hurt, the bag, the view from behind, the pause menu, and leaving and opening the world again. The pictures looked right and OpenGL had no errors. With a busy PC at 1600 x 900, Competitive drew about 4,300 pictures a second with frames in between and 1,900 without. That says that they work, and isn't a comparison with OneClient.

Not tried: a visible window, a real server, players' real skins, other graphics cards, and players who sneak.

### Chests, signs and heads

Minecraft draws every chest, sign and head anew in every frame. `Still.java` waits until those in a section of the world stay the same for 10 frames, then keeps their shapes together with the graphics driver, sorted by texture. Whatever moves, such as an opening lid, is drawn as before, and any change starts the wait again. Sections with players' heads are kept for two seconds at a time, since skins arrive late. It's off with packs that change these models or make them glow. Banners wave, and beds are ordinary terrain in 1.8.9, so neither is part of it.

Tried on 2026-12-26 with 400 of each, on the software renderer and with other work on the same computer. Time of the game's thread in a frame, in milliseconds:

| | None there | Drawn one by one | Kept |
| --- | --- | --- | --- |
| Ender chests | 14.7 | 16.9 | 14.2 |
| Signs with three lines | 15.4 | 30.3 | 15.6 |
| Creeper heads | 11.1 | 16.8 | 14.9 |
| Players' heads | 10.7 | 15.3 | 10.0 |

Pictures with and without it were the same up to what moved by itself (clouds, particles, messages). Also tried: a chest that opens and shuts, a changed sign, another head in the same place, night, a torch put beside them, and breaking them.

Not tried: a graphics card, a real server's lobby and players' own skins on heads.

### The server's render distance

A 1.8.9 server doesn't say how far it sends chunks. `Terrain.java` looks twice a second at which ones came, and once nothing new comes for three seconds, terrain is kept, searched and ticked only that far, plus one chunk. The player's own render distance isn't changed: fog, the lens and what the server is told stay the same. When more comes, the limit grows. Each change builds the terrain again, which can show for a moment after joining. "Match the server's render distance" in Settings, World turns it off. Own worlds and replays don't use it.

Tried on 2026-12-26 with two games on one computer, a host that sends 6 chunks and a guest set to 32, on the software renderer. The guest kept 3,600 sections instead of 67,600. Four turns of on and off with simple graphics in a tiny window took the game's thread 3.5 and 4.1 ms a frame with it, and 8.6 and 8.7 ms without. No loaded chunk was outside, and the pictures were the same. With Enhanced there was no clear difference, since drawing without a graphics card hides it. After a teleport of 400 blocks it grew for a moment and came back. Not tried: a graphics card, a real server, and one that leaves out empty chunks.

### The F3 screen

The Debug screen plugin sorts the lines into twelve groups, like [BetterF3](https://modrinth.com/mod/betterf3) does for newer versions. Each group has a side, a place and two colors, and each line can be turned off. Sparrow's own renderer adds its shader, sections, triangles, the graphics card's time and which part draws what. `Facts.java` collects the facts and `facts.rs` arranges them. "Minecraft's own" brings the original lines back. A server that asks for less debug information still gets that.

Tried on 2026-12-26 in a world of one's own: the usual groups, sliding in, moved and recolored groups with both graphs, the crosshair instead of the axes, and Minecraft's own lines. Not tried: a server that asks for less information, and a graphics card.

### What a server's rules forbid

`NO_AIM` in `crates/bridge/src/book.rs` lists the servers whose rules Sparrow knows, now only Hypixel. "Keep to servers' rules" on the page Every plugin is on from the start. There the game doesn't tell plugins what such rules forbid, their readouts are hidden, a message names them after joining, and the list of plugins says why each is off. The player can turn it off. The note says that a server may ban for it.

Tried on 2026-12-26 with two games on one computer and `localhost` in the list for that build: the message, the hidden readouts and the list. Not tried: turning it off while on a server, except in a test of `book.rs`, and Hypixel.

### Third person animations

Minecraft 1.8.9 shows little of what other players do. The plugin Third person animations does what [Not Enough Animations](https://modrinth.com/mod/not-enough-animations) does for newer versions: eating and drinking, maps in both hands with what is on them, ladders and vines, reins, rowing, a compass or clock held up, a body that turns with bows and blocking, and no jump from one pose to the next. `Limbs.java` sets the angles after the game did, also for armor. It only draws. Crawling, shields and the second hand aren't in 1.8.9.

Tried on 2026-12-26 with the player from outside: each of them, except vines, drinking and a clock. Not tried: other players and armor.

### Fixes of performance and bug-fix mods

Built in and always on. The lists the owner gave are [UsefulMods for 1.8.9](https://github.com/TheUsefulLists/UsefulMods) and Fabulously Optimized.

| Problem in 1.8.9 | What Sparrow does |
| --- | --- |
| Creatures behind walls are drawn | `Sight.java` leaves them out in first person and keeps their names, which Minecraft shows through walls |
| Hits use the direction of the last tick, up to 50 ms old | The own player's look is the one the mouse shows |
| Held keys are forgotten when a screen closes | They keep working |
| Java's cleanup stops the game when the world changes | Left out |
| A server can test for files with `level://` addresses | Declined, except for the pack of a world |
| Teams and scores that don't exist fail over and over | Ignored |
| Every line of the log waits for the disk | A thread of its own writes it |
| Other programs take time from the game | It starts slightly above their priority |
| A chunk that changes while it is being saved is lost (MC-119971) | The newest one always waits for its turn. Chunks are also written in larger pieces |
| The network waits while the game works through what arrived | It only waits for the moment in which one task is taken |
| Hundreds of errors when leaving a world | What arrived for it is dropped |
| Closed pictures, maps and the lists of redstone torches stay in memory | They are freed, the last two with their world |
| Large pictures of resource packs fill the memory | The icons in the list are shrunk to 128 pixels |
| Closing the menu starts sounds that weren't stopped | Only paused sounds go on |
| Changing the language loads every resource again | Only the language is loaded |
| A portal closes the chat | It stays open, and so do Sparrow's menus |
| Grass in front of the camera pulls it closer in third person | The camera passes it |
| Creatures above and below the world are black | They get the light of its edge |
| Chests, signs, heads and banners behind walls are drawn | Left out, as creatures are |
| Banners stop showing after 256 designs | The oldest design makes room |
| Impossible addresses, players without an entry, keys out of range and very long sign messages cause errors | Ignored |
| Your own arm is in the wrong place while riding | It is where it belongs |
| Dust of sprinting while in the air | Left out |
| Light that follows a block takes a millisecond and more, and leaves wrong places | `Lights.java` works it out in another way and only tells the world about places that really changed |
| Skins of players who left stay in memory | They are freed when the world changes, except those of listed players |
| Large resource packs take long to load | The smaller versions of each picture take a fiftieth of the time and look the same |
| Leaving a world of your own sometimes freezes the game for good | It no longer waits for a server that already stopped |

Also there: faster terrain search and chunk lookup, faster removal of creatures and chests, two waits for the graphics card less per frame, fewer frames in the background, resizing after fullscreen, and Mojang's fix for the hole in the log library.

On 2026-12-26 the game froze for good on the owner's PC in the middle of a match, and Windows closed it. When an arrow hits a block exactly where it already is, such as the top of a slab, Minecraft divides by zero and the arrow's place is no longer a number. `Sight.java` then looked along a line that never ends. Tried in one's own world: a slab at 8 4 12 and `/summon Arrow 8.5 4.5 12.5 {Motion:[0.0,-0.5,0.0]}` froze the game at that spot, and with the fix it played on. The recording of the match has such an arrow just before the freeze, but nothing wrote down where that game itself was stuck.

With 150 villagers behind a wall, a frame took 0.8 to 0.9 ms, and 1.0 to 1.3 ms without the wall. Six threads that build terrain were slower than Minecraft's two (541 to 740 ms against 323 to 358 ms for 16 chunks), so it stays at two.

The freeze when leaving a world was found on 2026-12-28 while trying wgpu 31, in 2 of about 18 runs that opened a world and left it. The client gives the world's server a last task and waits for it, but the server also stops by itself when the player leaves. A look at the threads showed the client waiting and no server. With the fix, 40 of 40 runs left the world.

The fixes since "A chunk that changes" were built 2026-12-25 in `Fixes.java`. The game was run with all of them on the software renderer: saving and opening a world again, chests behind a wall, grass behind the player and a pig at 300 blocks. The others were only compiled and loaded: no real server, no large pack, no ride and no portal was tried, and none was measured.

Minecraft saves everything every 45 seconds. That was measured on 2026-12-25 before spreading it out: in a world with 12 chunks of view on eight cores, the longest step of the server in each of 24 looks over 96 seconds was 4 to 29 ms, and it has 50. So it stays as it is.

Left out: HitDelayFix, since it changes combat. Tick Dynamic, Chunk Pregenerator, NetherPortalFix and Born in a Barn change the world's simulation.

Measured on 2026-12-25 on eight cores without a graphics card. A lamp that comes and goes took 0.43 to 0.54 ms instead of 2.6 to 3.4 ms, 200 of them in a row in a new world. Digging ten holes of 7 blocks each and waiting left 17 of 230,400 places with the wrong sky light instead of 95, and none with the wrong lamp light instead of 5. The world as it was made had none of the first and Minecraft's 5 of the second. A made-up pack with 600 pictures of 128 pixels loaded in 1.5 to 1.7 s instead of 6.4 to 6.7 s. Its smaller pictures were compared with Minecraft's: 217,569 pixels the same and 31 one step off. Standing still, the game's main thread made about 8 MB of garbage a second, and uploading animated pictures took 0.06 ms of a tick, so both stayed as they are. Drawing name tags, models and particles in larger pieces needs a real graphics card to measure and isn't done.

A chunk could get lost when the player left a world: the game closed the world's files while its server still wrote to them. Now only the server closes them, after everything is written. The error showed up once in the test game on 2026-12-28 and not in the four times a world was left since.

## Themes and the editor

The editor's new layout was tried in the test game on 2026-12-24 at 854 by 480, 1280 by 720 and 2560 by 1440: moving, snapping and scaling, settings beside an element, choosing several, the right-click menu, the lists, the HUD's scale and themes, undoing a plugin's setting and a theme, the preview of a larger screen, examples, the parts of single elements, and the switch to the menus. Items follow the HUD while it is zoomed. That run showed that a scoreboard's lines overlapped when the HUD was larger, which is fixed. The launcher's theme editor was looked at as pictures at 1280 by 800 and 960 by 600. Tests cover locking, lining up, keeping together and copies of shared parts. Not tried in a game: setting a key there, Alt, installed fonts and Minecraft's own menus.

Tried in the real game on 2026-12-23 with a profile that has its own `hud.kui`: a rotated hotbar whose items turn with it, a rotated and glowing health bar, a rotated picture from the resource pack, a picture the pack doesn't have (the theme's shows), a round mask, and a border that stretches with the blend mode Add. A locked part stayed in place when dragged, and the full editor opened with rulers and locks. The normal HUD looks the same as before. Multiply, repeating borders, rotated glass, the border dialog and Space evenly were looked at in the launcher's editor.

Limits:

- Parts that Minecraft draws itself, in themes that don't use `game`, don't turn.
- On the title screen, pictures from a resource pack refresh only once a world is open.
- Resizing a rotated element shifts it a little.
- The launcher has no resource pack, so it shows the theme's own picture.
- Older versions of Sparrow refuse a shared profile that contains pictures.

## Servers in the main menu

Tried on 2026-12-24 with two test games, one as a server. The menu shows where the server let the player in, also after the player was moved elsewhere before leaving. It is written down in the background about seven seconds after joining. Whoever leaves earlier gets the place they left. A network that moves players between servers, such as Hypixel, is untested.

Letters that Minecraft 1.8.9 has no picture for, such as the emoji Hypixel hides in its scoreboard, are left out like in the original. Words in the main menu stand on dark plates or have a hard shadow, so they can be read over any scene.

## Plugin tools

Tried in the real game on 2026-12-23 with two builds of a test plugin. Replacing its file while playing showed the new build's text within two seconds, with a message. A second plugin dropped on the window was copied to the plugins folder and stayed off. The first try found that both only worked while a menu was open, which is fixed. The game pauses for a moment while it loads a build. The slowest frame around it took 251 ms.

Settings opened from the main menu at 1366 × 768, 1500 × 900, 1600 × 900 and 1920 × 1080 leave the player in full view beside the page. At 1280 × 720 there is no room, so the player leaves the picture. The page moves to the left when that makes enough room.

Screens of plugins were tried on 2026-12-24 with three example plugins and one that hangs on purpose, at 1280 × 720 and 854 × 480: opening them from the quick menu, with their keys and from the interface editor, a stopwatch with laps, a list with typing and ticking, tables and charts, a careful question, slots, the settings page, a widget in the pause menu, a plugin that was stopped and started again, and making all plugin colors follow the theme. The launcher's two questions about what a plugin may see were looked at as pictures. Not tried in a game: undoing the change of all colors, widgets of plugins that also show on the HUD, one color for a plugin, and a table filled by real fights.

The launcher's pages for versions, making a plugin and shader settings were checked with tests and pictures. Nobody has used them by hand yet.

## How the world is drawn

For Competitive and Classic, Sparrow draws the ground and water from the game's finished meshes, with its light and fog, in `crates/bridge/src/plain.rs`. `mod/src/kestrel/Terrain.java` finds what is in the picture, and one list on the graphics card has all the draws. Minecraft still draws its sky, clouds, creatures, particles and the hand. Compared on 2026-12-24 with the same moments drawn by Minecraft itself (day, dusk, night, under water, the End, chests, a sign, creatures, colored glass and third person), at most 0.4% of the pixels differed visibly, all on things that move. On an RTX 5070 Ti at 1280 x 720, flying above a taiga without a frame limit, the middle frame took 0.97 ms instead of 4.34 ms at 32 chunks and 0.62 ms instead of 0.39 ms at 12 chunks. Sharing the picture costs a fixed 0.2 ms, which only shows above 1,000 FPS. Not compared: the Nether, other resource packs, other graphics cards.

For the other shaders, `mod/src/kestrel/World.java` passes on the game's finished block meshes, block numbers, light levels, block pictures and camera. Sparrow draws the ground, water, sky, light and shadows from those.

Minecraft still draws creatures, chests and the block outline, and also rain and particles in shaders where those are Simple, onto an empty picture without light. Sparrow gets that picture and how far away each point is. Solid parts join the world before it is lit. See-through parts go over the result. The hand comes as a second picture of the same kind, since it has its own lens.

While the sun or moon casts shadows, Minecraft draws creatures and chests once more from the direction of that light. Sparrow adds the result to its own shadow map and Minecraft's round shadows stay off. Sparrow also draws the cracks in blocks, blindness and night vision, and tells the game which camera settings to use.

Items in the hand get the same materials and light as blocks. Torches and other lights shine in the hand and on the ground, unless **Light from held and dropped torches** is off.

Light is traced through the 256 × 256 blocks around the player. Terrain beyond that is drawn with the game's own light levels.

Not tried yet: other graphics cards, other resource packs and long sessions. A run of 11 minutes on 2026-12-25 through 3,000 blocks of new land with a replay recording had no errors. Java's own memory went up and down between 0.5 and 1.0 GB, and the whole process grew from 1.8 to 2.2 GB and was still growing when it was stopped, so a leak outside Java isn't ruled out.

## OptiFine resource packs

Sparrow reads what packs put into `optifine/` and `mcpatcher/`, written from the public descriptions of OptiFine, MCPatcher, Animatica, OptiGUI, Entity Model Features and Entity Texture Features. Nothing of their code is used. A file that makes no sense is left out alone, with a line in the log.

| Kind | What works | Code |
| --- | --- | --- |
| Connected textures, custom skies | See above | `Connect`, `Skies` |
| Moving pictures | `anim/*.properties`, also interpolated | `Moving` |
| Container pictures | By container, name, size, biome and so on | `Windows` |
| Creature pictures | Random ones with rules, glowing parts, blinking, armor | `Faces` |
| Models | `cem/*.jem` and `.jpm` with variants, own pictures, glow and animations, for creatures, armor, players, chests, signs, banners, the enchanting table's book, boats, minecarts and heads | `Shapes`, `Sums` |
| Skins of players | What Entity Texture Features reads from the marker in a skin: glow, shine, see-through parts, blinking, a longer jacket, a nose | `Skins` |
| Items | Pictures, models, armor and glints by name, damage, enchantment, stack and other data | `Wares` |
| Colors | `color.properties`, palettes, lightmaps | `Tints` |
| Blocks | Natural textures, better grass, glowing parts | `Connect` |

Skins see-through for more than 60 percent stay solid, and so does everyone on another team.

Tried in the game on 2026-12-26 with a pack made for the test (`OpenGL error 0`, no message about a class that looks different): each row above. For models a creeper, pig, zombie with armor and a held sword, sheep wool, player in all three views and the inventory, chest, sign and creeper head. For skins the mod's own sample skins.

Not supported: 3D sprites and attachment points in models, `nbt()` and what only a server knows in animations, the `root` part, `_baby` models, left and right halves of a large chest (`chest_large` works, as in OptiFine for 1.8.9), leash and fire positions, custom capes in skins, several layers of one horse picture, loading backgrounds, the time of `xporb`, and larger fonts, since Sparrow draws its own text. The own arm in first person shows no glowing skin.

Not tried: a finished pack from the internet, other players' skins on a server, Nether and End colors, sign and boss colors, rain and thunder lightmaps, banner and book models, horses, the dragon, and rules by biome, height or weather.

## Freecam

`Free.java` makes the camera an entity of its own that isn't in the world. The player stays the one who moves, falls and tells the server where they are, with keys that do nothing meanwhile. Clicks do nothing either, unless the plugin allows them, and then they count for what the player looks at. `book.rs` keeps the plugin from every server while "Keep to servers' rules" is on, which a test covers.

Tried in one's own world on 2026-12-26, with pictures: flying and turning while the player's place and direction stayed the same, the player seen from outside, the hotbar and hearts, camera 2 kept its place after camera 3, a closed glass room that stops the camera with "Nothing" and lets it out with "Glass and doors", moving the player meanwhile, damage ending it, and hanging in the air after the floor was removed. Not tried: a real server, another player's view, breaking and placing blocks meanwhile, riding, and Sparrow's shaders.

The first version left every player out while the camera was off, also the one on the main menu. Fixed on 2026-12-26 and seen again on the main menu and in third person in the test game on Windows. The build that tests itself now checks this. Not tried again: another player in a world, and the camera itself.

## Hotbar and pickups

`Bar.java` hangs each item of the hotbar on two springs, one for its size and one for its tilt, and pushes them when the item in a place, its count or its wear changes, or the player switches. Reduced motion leaves them as in Minecraft. The theme moves the frame, the item's name, the bar and the sparks.

Plugins are sent at most 4,096 bytes with an update, so `host.rs` adds the names and colors of picked up items itself and the plugin only knows numbers. Experience counts what the server says about the total, and joining a world doesn't.

Tried in one's own world on 2026-12-26 with pictures of single moments: the frame swinging past its place, the chosen item larger and tilted, a level with sparks, five new things with three lines at once, the other two after the first ones went, a named and enchanted sword in its color, and pictures on the right. Not tried: how the movement feels at a usual frame rate, since this machine draws about 12 frames a second, and a real server.

## On a Mac

Sparrow draws with Metal, without MoltenVK or ANGLE. `share/metal.rs` makes each shared picture as an IOSurface, which `gl/metal.rs` also gives to the game's OpenGL. Vulkan does the same in the `vulkan.rs` files beside them.

- There are no signals between the two. OpenGL sends its work with `glFlush` before Metal starts. Metal's work is waited for until the system has scheduled it, and OpenGL then gets the surface anew. A small program on macOS 15 and 26 compared 60 pictures each way: leaving out either of the last two steps showed old pictures, and with both every picture was right.
- Apple's OpenGL stops at version 2.1. Shared pictures are textures that count in pixels there, colors are stored blue first, nothing is drawn without corners, and a frame with only depth has to be told that it has no color.
- The game's own work on the card can't be timed there, and the card's load and temperature aren't known.
- Mojang has no Java 8 and no LWJGL 2 for Apple's processors. There the launcher gets Java from Azul (Zulu 8) and LWJGL 2.9.4 from MinecraftMachina on GitHub, the build that Prism Launcher uses, so the game runs without Rosetta. Both are pinned by size and SHA-1 like everything else, and only these two servers are asked besides Mojang's. Macs with Intel's processor keep Mojang's.

Tried on 2026-12-27 on GitHub's Mac (macOS 15, Apple processor, the game in Rosetta) with pictures: the main menu, Minecraft's own look and Photoreal in one's own world, the empty hand, an enchanted sword, third person and the HUD, without an OpenGL error. That Mac has no OpenGL on its card, so it drew 1 to 5 frames a second, which says nothing about real ones.

Tried again on 2026-12-27 without Rosetta, on macOS 15 and 26: the arm64 Java started, and Competitive, Classic and Enhanced 2 had the right pictures in first and third person, without an error. Compared with Rosetta on the same kind of machine, the middle frame got 11 to 50% shorter from native Java alone. OpenGL is drawn by the processor there, so that says little about a real Mac.

The owner played on a MacBook Air (M3, 16 GB, macOS 27) on 2026-12-26 and reported 120 frames a second with Competitive, 107 with Classic and 26 with Enhanced. That was still through Rosetta and before the HUD became a picture of its own. 120 is also Minecraft's usual frame rate limit, so Competitive may be faster than that. The preset, window size, render distance and place aren't known, and nothing says yet what holds Enhanced back. Not tried or not reported: full screen, sound, controllers, macOS 26 in the game, native Java on a real Mac and on macOS 27, and Macs with Intel's processor.

Reported by the owner from that Mac on 2026-12-27, flying around in Hypixel's SkyWars lobby, as average, slowest 1% and slowest 0.1% in frames a second: Competitive 120, 53, 43; Classic 120, 49, 32; Enhanced 1 29, 15 and none; Enhanced 3 16, 13 and none. VSync held the first two at 120. With it off, the owner reported Competitive 315, 115, 90 and Classic 299, 107, 93; Enhanced wasn't run again. Which build it was isn't confirmed. The goal is 400 with Competitive and 300 with Classic.

### How the HUD is drawn

Since 2026-12-26 the HUD is a picture of its own that is clear where nothing is. It is drawn again at most 125 times a second and laid over every frame in between, so in those frames the game's OpenGL and Sparrow's device take turns once less. Blending or glass on the HUD needs what is behind it, so with those it is drawn every frame as before.

Measured on 2026-12-26 on Windows with an NVIDIA card, 844 by 470, 12 chunks, in one's own world, the middle frame of three stretches of 6 seconds: Competitive went from 0.94 to 0.96 ms down to 0.73 to 0.77 ms, and Classic from 1.26 to 1.33 ms down to 1.06 to 1.14 ms. Enhanced 3 showed no difference beyond its own spread of 3.7 to 4.6 ms. On a display with more than 125 Hz, the HUD's own movement has fewer steps than the display could show.

## Starting the game

The launcher's settings have these under Game since 2026-12-25: memory, window size, the strongest graphics card, GameMode and MangoHud where Linux has them, Java options, environment variables and a program to start the game through. They are for this computer, not for a profile. Java options come after Sparrow's own, so they win. An option for another garbage collector replaces Sparrow's.

Automatic memory is 2 GB. Since 2026-12-26 it is 3 GB when the resource packs in use have over 64 MB on the disk and 4 GB over 256 MB, but never more than three eighths of the computer's memory or less than 1 GB. The setting shows the amount, and leaves out choices that are larger than the computer's memory. The limits are estimates and weren't measured with large packs.

- `kestrel-launcher --launch`, `--profile NAME`, `--world FOLDER` and `--server ADDRESS` play right away. Profiles and servers have a button that puts such a shortcut on the desktop. A shortcut never replaces a file.
- After a crash the launcher says why when it knows: Java's options, memory, a full disk, the graphics driver, a damaged file or Sparrow itself. Its report has the log, Java's own crash file, Minecraft's report and the plugins. Names, sign-ins, the home folder and numeric addresses are taken out. A report can be saved, or put on mclo.gs after a dialog that says so.

Tried on 2026-12-25 in the real launcher on Linux with `--launch`: the game got the memory, size, options, environment and wrapper that were set. The shortcuts were made by tests on Linux and under Wine. Not tried: a laptop with two graphics cards, GameMode, MangoHud, a real crash of a graphics driver, and mclo.gs itself, since that would publish something.

### Launch control

Since 2026-12-26 a page opens after Play. It shows the six steps of a start with their times, and what the game writes. `apps/launcher/src/control.rs` follows the game's log and knows the steps by Minecraft's own lines and Sparrow's `Ready.` at the end. The launcher hides or closes at that line, not when Java starts as before.

- Settings, General has a switch for it, which is on at first. When it is off, the launcher shows Home and hides as soon as Java starts, as before. Details beside Playing still opens the page.
- The log can be searched and narrowed to warnings and errors. The last 5,000 lines stay in memory and 200 show. The file has everything.
- The command that started the game shows without the session, the player's id and the list of libraries. Sessions, the home folder and numeric addresses are taken out of each line. Copying also takes out the player's name.
- Cancel and Force close end the game's process and what it started. That counts neither as a crash nor as a sign that the plugins work. A check of the files that was cancelled goes on without starting anything, since it can renew the sign-in, and the next start uses it.
- Other builds have the log but no steps, since they don't tell when they are open.

Tried on 2026-12-26 in the real launcher with the test game on Linux: a start, hiding at the end of it, Cancel in the last steps, Force close with the keyboard, and a crash made from outside, which brought the page back with the reason. No process stayed behind. Not tried: Windows and macOS, a signed-in player, a first download with its percentage, a game that is really frozen, and a game inside another program such as GameMode.

## Signing in

`crates/account` opens Microsoft's page in the player's own browser, with PKCE and a new secret each time. The browser comes back to `http://localhost` on this computer. Sparrow never sees the password. The code then becomes a Minecraft session through the servers listed at the top of `crates/account/src/web.rs`.

- `account.bin` in Sparrow's data folder keeps the sign-in, encrypted for the current Windows user. Signing out deletes it. `accounts.bin` beside it has everyone who is signed in. On Linux the desktop's keyring keeps it. On a Mac both files are encrypted with a key that the login Keychain has as "Sparrow sign-in". Until 2026-12-27 a Mac forgot the sign-in whenever the launcher closed. Tried that day with made-up accounts and the real Keychain of GitHub's Mac: a new start of the launcher still knew the player. Not tried: a real account on the owner's Mac, and the game's Java reading it.
- A session is renewed before playing when it has under six hours left. Without a connection, single player still works.
- The game gets the session on its command line, as with Mojang's launcher. Minecraft 1.8.9 writes it to its log, so `crates/stock` adds a rule to the log settings that leaves that line out. Never print or log a session.
- Sparrow's registration belongs to the owner. Mojang approved it, and the owner has been signing in with it for days, as they said on 2026-12-26. Minecraft answers a registration that isn't approved with 403.

Not tried yet: a real account all the way into a server.

## Rules

- Never commit or ship anything from Minecraft, including renamed or decompiled classes. `mod/build.py` keeps those in ignored `out/mod/tools`. The finished add-on holds Sparrow's classes and [ASM](../mod/ASM-LICENSE.txt).
- The download only connects to the hosts listed at the top of `crates/stock/src/fetch.rs`.
- Releases only start the game for someone who signed in and owns it. The `unsigned` feature also starts it as a local player, for development. Signed-in servers refuse such a player.
- The game's folder is `minecraft/game`. Sparrow doesn't change worlds or settings of other launchers.

## Build it

Play once so the game is downloaded, or run `cargo run -p kestrel-stock --example start --features unsigned -- FOLDER`. You also need a Java development kit, 9 or newer. Then:

```
python -B tools/build-client-plugins.py
python -B mod/build.py --game FOLDER --release
cargo run --release -p kestrel-launcher --features unsigned
```

To try profiles, backups and a crash with the launcher and the game together, build the add-on with `--trial` and run the tests whose names start with `real_games`, as the comment above them in `apps/launcher/src/walk.rs` says. One plays several games with different profiles and crashes one. The other switches back and forth inside an open world.

Add `--trial` to the `mod/build.py` command for a build that tests itself. Start the game with `-Dkestrel.trial=FOLDER`. It makes a world off-screen, saves pictures of the HUD and menu, prints frame times and quits. The starter plays in a folder called `test`. Give it another name after the add-on to run several at once. With `-Dkestrel.scenes=all` it visits different times of day, weather, water, the Nether, the End and window sizes instead. Name some of them, such as `day,rain`, to visit only those. With `-Dkestrel.menus=FILE` it follows the clicks, keys and pictures listed in a file, one on each line. The steps are in `mod/trial/kestrel/Trial.java`.
