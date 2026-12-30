# SkyBlock plugins

What the SkyBlock mods and modpacks offer, each thing once, as Kestrel plugins for Minecraft 26.4.1. Collected on 2026-12-29 from the mods' own pages, not from trying them. The owner wanted all of it "in a Kestrel way", with as little overlap as possible. All five waves are built since 2026-12-29: 48 plugins, nearly all with one engine, `crates/sky`.

**None of it was tried on the real Hypixel.** That needs the owner's account. It is tested with text written after Hypixel's format, and a part of it with made-up data in the game. [What was seen there](minecraft-26.md#skyblock) and what wasn't is in the notes about 26.4.1.

**Read:** SkyHanni, Skyblocker, NotEnoughUpdates, Skytils, SkyblockAddons and its fork, Odin, Firmament, SkyOcean, SkyBlock Profile Viewer, BetterPV, Custom Scoreboard, Danker's, Aaron's, Partly Sane Skies, BloomModule, Skyblock Overhaul, SkyBlock Enhancements, Feesh, RiccioFishingUtils, Bazaar Utils, BtrBz, SkyCofl, MarketGuard, ScamScreener, Stella, NoFrills, Devonian, Athen, IQ, Noba, Cookies, Skysoft, Legacy Skyblock, Skyblock Tweaks (both), CaribouStonks, DulkirMod, SkyCubed, SkyGuide, SkyLens, Apec, Iconographic, Catharsis, Enhanced Storage, SkyRecipes, SkyBlock Item List, Fancy and Modern Warp Menu, Dungeons Guide, Secret Routes, Scatha-Pro, SCT, Ping Offset Miner, DyeAddons, Seymour Analyzer, SkyBlock RPC, PackCore. NoammAddons has no list on its page. Some pages, such as Firmament's and NotEnoughUpdates', say that their list isn't complete.

**Packs:** SkyBlock Enhanced (new and 1.8.9), Skyblocker's, the ones for Lunar and OneClient, ALAND's, Fiyrthgu's, Hypixel Quality Life, All Skyblock. Nearly every new one is SkyHanni, Skyblocker, SkyOcean, a profile viewer, an item list and Catharsis, with mods for speed and looks around them.

## Shared parts, built once

Six mods have their own Livid finder, eight have their own prices in tooltips. Here each part exists once.

| Part | What it does | Where |
|---|---|---|
| Menus | Reads a chest menu: color a slot, write on it, add to its tooltip, stop a click | `seen.rs`, `ctx.rs` |
| Marks | Box, glow, line, ring, beacon and text on a block, creature or item | `ctx.rs` |
| Prices | Bazaar and auctions from Hypixel's public lists without a key, and what an item is worth with its upgrades | `prices.rs`, `value.rs` |
| Tracker | Counts drops, coins and time, for a session or in total, by profile | `keep.rs` |
| Alerts | Large letters, a sound or a line for anything that happens | `ctx.rs` |
| Item facts | Recipes, people and places, from two collections on GitHub under the MIT license. The player's computer gets them | `facts.rs`, `net.rs` |
| Rooms | Which room of the Catacombs this is, and how it is turned | `rooms.rs` |

A plugin's file in `plugins/client/sky_*.rs` has only its name, its words and its settings. What it does is in `crates/sky/src/features`.

## Built, by plugin

### Screen
- **SkyBlock HUD, stats, coins, place, skill**: the layout like Apec, speed, effective health, cold, pressure, wind, soulflow, quiver, magical power, tuning, mayor, party, bank, gems, name of a new place, red picture at low health, profit of everything picked up.
- **Tab widgets**: any block of the player list on the HUD, and its people in order.
- **SkyBlock timers**: events, forge, cookie, potions, cakes, lanterns and flares, beacon, Dark Auction, bosses of the Crimson Isle, Jerry, Ubik's Cube, Stonks Auction, items that change while carried, daily things, reminders of your own.
- **SkyBlock pet**: last level, wrong pet, candy, price of leveling.
- **SkyBlock abilities**: seconds on the items, masks and Phoenix, Gyrokinetic Wand, Etherwarp, Fire Veil, summoned souls.

### Items and menus
- **Item prices**, **Item guard**, **Item marks**, **Tooltips**, **Storage**, **Menu buttons**.
- **SkyBlock items**: search, recipes, uses, favorites, a calculator, and sums on signs that ask for a number.
- **Craft helper**: a tree of what is missing from everything you own, and what minions earn.
- **Item look**: another name, picture, color, armor trim and shine, only for you.
- **Warps and map**: every warp, a map of the island, and the way to a place or person.

### Money
- **Bazaar**: orders, beaten and filled, best way to sell, order book, daily limit, what is left of a cancelled order.
- **Auction house**: search, sold and expired, outbid, cheap ones, coins for a point of power, a price to sell for.

### Fighting
- **Slayer**: every boss with its own help, times, minibosses, drops and profit.
- **SkyBlock bosses**, **Kuudra**, **Crimson Isle**.

### Dungeons
- **Dungeon**, **Dungeon map**, **Dungeon loot**, **Dungeon bosses**.
- **Dungeon puzzles**: ten puzzles, the terminals and three devices of floor 7, with practice.
- **Dungeon secrets**: remembers what you found in each room, and routes that you record.

### Gathering
- **Garden**, **Mines**, **Fishing**, **Foraging**, **Things to find**.

### Events and the Rift
- **Diana**, **Rift helper**, **Chocolate Factory**, **SkyBlock minigames**, **Seasons**.

### Chat and people
- **SkyBlock chat**, **SkyBlock party**, **Scam warnings**, **Discord status** with place, purse and slayer.
- **Player profiles**: skills, slayers, dungeons, worth, weight, pets and missing accessories. It needs Kestrel's own small server, `server/profiles`, which isn't running yet. Until then the plugin says so.

## What is already there for every server

Waypoints, clean chat, copy and search, item cooldowns, picked up items, hide clutter, particles, sounds one by one, zoom, time and weather, held item position, block outline, toggle sprint, FPS and other counters, shaders, animations and what makes the game fast. The packs need about 40 separate mods for these. SkyBlock plugins use them instead of having their own.

## Not built

Found in some mod, and not in Kestrel:

- **Dungeons and Rift:** a ready list of secrets, since none is free to use. Laser and lava puzzles and timite in the Rift.
- **Gathering:** fossils, temples of the Starborn, combining shards, medals of Jacob's contests, the pitch of the Moonglade Beacon as a sound.
- **Events:** games on the Abiphone, "follow the arrows" of Diana.
- **Menus:** a round menu, a full screen for the wardrobe, a map of all islands to click on (there is a list with search and a map on the HUD), scrolling and scaling tooltips, icons for stats in them.
- **Looks:** another skin or model for an item than one of Minecraft's own, and resource packs made for Catharsis and Firmament.
- **Party Finder:** stats of everyone at once. A key looks up the leader, because Hypixel forbids lookups that nobody asked for.

From memory, so check these first when something is wrong: the dance of the Mirrorverse, berberis, living metal, times in the dojo, the weight in Player profiles, and what the profile server gets from Hypixel.

## Left out on purpose

- What plays for the player: queueing, accepting, kicking or inviting by itself, clicks and answers by a key, faster clicks than the player's own, automatic coordinates and messages that nobody pressed for.
- What shows who hides behind a nickname. Hypixel's API policy forbids it.
- Slot machines for loot, a private chat of our own, ranks and names for donors, jokes such as a crash on death.

## Rules

- Hypixel says that anything that automates a player's action is forbidden, that whatever doesn't clearly fit an allowed group counts as forbidden, and that it approves no mods. Its article refuses automated reading, so this comes from what a search engine quotes of it; read [the page](https://support.hypixel.net/hc/en-us/articles/6472550754962/) before this is released. Solvers, marks through walls and stopped clicks in puzzles are common in popular mods and still not clearly allowed. In Kestrel they start off, say so, and never show what is hidden behind walls unless it is a known fixed place or something the player found.
- [Hypixel's API policy](https://developer.hypixel.net/policies): bazaar, auctions and news work without a key and may be asked again and again. Everything about players needs a key, which must never be inside a mod. So only Kestrel's own server has one. It keeps answers for hours, and nobody is looked up by itself.
- The same policy forbids that an AI assistant asks the API or reads its answers. Agents who work on Kestrel use the documentation and made-up data in `skyblock/made-up`. On 2026-12-29 an agent asked six addresses only whether they answer, before it had read this, and kept none of the content.
- Licenses: MIT, BSD, Apache and Zlib code may be used with its notice. Places, rooms and puzzles are partly from Odin, with its notice in `crates/sky/data/LICENSE-Odin` and in every package. Code under MPL, LGPL, GPL or AGPL, or without a license, was only read for what it does.
- Kestrel isn't affiliated with Hypixel.
