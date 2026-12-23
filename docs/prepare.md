# Building the Rust game's files on the player's computer

Status: design only, written 2026-12-23. The owner wants this built once the Rust port is good enough to ship. Nothing here exists yet unless it says so.

The goal is a Rust client that ships no Minecraft files. It makes the ones it needs from the player's own 1.8.9, then adds Kestrel's renderer, menus, themes and plugins on top.

## How Horizon does it

Read from [Horizon](https://github.com/horizon-rust/horizon) at `6ef6160d`, without running it. Horizon is LGPL. Learn from it, but don't copy its code into Kestrel.

It doesn't build the game itself from the player's copy. The rules, such as movement, mobs and redstone, are Rust code its contributors wrote while reading Minecraft's code, and they ship inside the program. Only assets and data are built on the player's computer, by `crates/horizon-prepare`:

1. **Find the game.** It looks in the folders of the official launcher and several others. Someone who signed in and owns the game can have it downloaded from Mojang instead. "Start it once" is there because the official launcher only downloads a version's files when it is first played.
2. **Check it.** `research-lock.json` pins the SHA-1 of the version file and the game. Libraries are checked against the version file.
3. **Copy assets and data** out of the jar: textures, models, fonts, recipes, loot and world generation settings. Sounds come from the launcher's asset folder.
4. **Ask the game for the rest.** Horizon ships small Java programs of its own, called exporters. They start Mojang's classes without a window, go through every block, item and mob, and write what they find: hardness, light, collision boxes, mob models, the creative menu and so on. Mojang's own data generator adds item, block and command reports.
5. **Record it.** A manifest keeps hashes of inputs and outputs, so a repeat run skips what hasn't changed. An output number tells the launcher when a new release needs different files. A lock stops two runs from writing at once.

Its authors measured about a minute for a fresh run. They also have a way to publish the finished tables so players don't need Java, but have published none, because whether that is allowed is undecided.

## What 1.8.9 changes

- **Fewer steps for the player.** `crates/stock` already downloads 1.8.9 and Java 8 from Mojang, checks every file and reuses intact files from the official launcher and Prism. Nobody has to install the game and start it first.
- **One jar is enough.** The 1.8.9 client contains the single-player server.
- **More has to be asked for.** This version has no data generator, and recipes, drops, biomes and mob models are in its code, not in files. Exporters have to cover all of them.
- **Short class names.** An exporter is written with readable names and renamed back when Kestrel is built. `mod/build.py` already does this for the add-on. Players never need the name list or the renaming tool.
- **No compiler.** Mojang's Java 8 can only run programs, so the exporters ship compiled.
- **It never changes.** 1.8.9 is finished, so its hashes stay fixed. Files are only rebuilt when Kestrel's exporters change.

`rust-port/oracle` in the separate `minecraft-1.8.9-rust` folder already proves the central idea. It runs Mojang's classes without a window and writes `block/table.rs`, `gen_tables.rs` and `states.rs`. Today those are compiled into the port. They have to become files that are made on the player's computer.

## The design

```
Mojang ── crates/stock ──> checked 1.8.9 and Java 8
                                   │
             crates/prepare ───────┤ copies assets from the jar
             exporter.jar ─────────┘ asks the game for its tables
                                   │
                                   v
                        prepared/1.8.9-N/   (never shipped)
                                   │
   Rust game + Kestrel's renderer, menus, themes and plugins   (shipped)
```

### Parts

| Part | Job | State |
|---|---|---|
| `crates/stock` | Download and check the game | Built |
| `exporter.jar` | Kestrel's own Java. Starts the game's registries and writes tables | To write, starting from what the oracle learned |
| `crates/prepare` | Runs the steps, checks results, writes the manifest | To write |
| `Prepared` in the port | The only way the port reads game data | To write |
| Launcher | A "Preparing Minecraft" stage after the download, with progress, Cancel and Try again | To write, HTML preview first |

### Steps

1. Take the lock. Stop if the prepared folder's manifest already matches.
2. Let `crates/stock` finish or repair the game.
3. Work in a new folder beside the final one.
4. Copy textures, models, block states, fonts, languages and texts from the jar. Sounds stay in `assets/objects` and are found through the index.
5. Start one Java process with `exporter.jar` and the unmodified game. It writes every table and ends. It gets no session and needs no network.
6. Check the tables: expected counts, every texture and model they name exists, and each file's hash goes in the manifest.
7. Rename the folder into place. A failed or cancelled run leaves the previous one untouched.

`N` is Kestrel's output number. The manifest holds it with the hash of the game, the exporter and each output. A changed number means a new folder. The old one is removed after the new one has started a game.

### Tables

| Table | Replaces in the port |
|---|---|
| Blocks: hardness, resistance, light, tools, material, flags | `block/table.rs`, `gen_tables.rs` |
| Block states and the model each one uses | `render/model/states.rs` |
| Boxes for states whose shape doesn't depend on neighbors | Part of `block/collision.rs` |
| Items: stack size, durability, food, tools, armor, names | `item/mod.rs` |
| Crafting, smelting and fuel | `inventory/recipes.rs`, `block/furnace.rs` |
| Biomes: heights, colors, surface blocks, spawns | `world/biome.rs` |
| Chest loot, trades, enchantments, potion effects | Parts not translated yet, too |
| Mob models: parts, positions, texture coordinates | `render/mob_models.rs`, `biped_model.rs` |
| Mob sizes, health, speed, sounds | `entity/mob.rs` |

Behavior can't be exported this way: movement, mob decisions, redstone, how caves and villages are put together, and shapes such as stairs that depend on neighbors. Those stay Rust code.

To check: whether every mob model can be created without a window. Its class builds the parts first and only draws later, but this hasn't been tried.

## Kestrel's own parts

Kestrel's renderer, shaders, menus, themes and plugins are ours, so they ship as they are. They are never written into the prepared folder. That folder stays plain 1.8.9 and can be deleted and rebuilt at any time.

The game looks for a file in this order, first match wins:

1. The player's resource packs
2. The theme, for menus and HUD
3. Kestrel's own files
4. The prepared 1.8.9 folder

- **Plugins** are the same `.wasm` files in both clients. The port needs the same host functions that `crates/bridge` gives them now, through `crates/plugins`. One test runs every plugin against both and compares the lines and changes they return.
- **The renderer** already works from data alone. The port hands `crates/render` the same description of the world that the add-on does.
- **Anything made from Minecraft's textures**, such as the atlas and surface maps, goes in a separate cache on the player's computer. It is named after the hashes of the prepared folder, packs and shaders.
- **Profiles, themes and `plugins.json`** are shared by both clients, so switching between Java and Rust keeps them.
- **Forge and other Java mods** don't work in the Rust game. They need Java.

## The port's own code

Horizon's method covers assets and data. It doesn't cover the port's code. Much of `rust-port` is a line-by-line translation of decompiled Minecraft, and building textures on the player's computer doesn't change that.

On 2026-12-23 the owner decided to ship the translation, and to consult an attorney before any of it is published. Until the owner says that has happened and approves publishing, the port stays in ignored `minecraft-1.8.9-rust/rust-port`, out of Git and out of every package. Pushing it to GitHub counts as publishing, even to a branch.

Useful to bring to the attorney:

- What was translated, from which source, and by whom. `rust-port/PORT_TRACKER.md` lists the parts, and file headers name the Java classes.
- Which parts were written another way, such as Kestrel's renderer, menus and plugins.
- What the player's computer makes and what the download contains.
- The [Minecraft EULA](https://www.minecraft.net/en-us/eula) and how sign-in checks ownership.
- The license Kestrel would put on the port.

If the answer is no, the fallback is to rewrite the translated parts. Someone who hasn't seen the decompiled code writes them from descriptions, and the oracle's recordings judge the result.

The Java client doesn't depend on this. Mojang's files come from Mojang, and the add-on that changes them in memory contains nothing of theirs.

Never publish finished tables or a prepared folder. Players make their own.

## When to start

Start when both of these are true:

- A survival world can be played from start to finish in the port without invented behavior. Mob AI and drops are invented today.
- The parts players notice match the oracle, including recordings that the authors never saw.

The attorney's answer is needed to publish, not to build and test privately.

One piece is worth doing earlier, whenever a table is touched anyway: read it through one `Prepared` type instead of compiling it in. That keeps the later change small.

## Order of work

1. `Prepared`, with the oracle's three existing tables as files.
2. `exporter.jar` and `crates/prepare` for those three, run from a command.
3. Remaining tables, one at a time. For each, the game must behave exactly as with the compiled table before that is deleted.
4. Assets, replacing the fixed path to the decompiled folder in `mc189_client.rs`.
5. The launcher stage.
6. Plugins, menus and renderer in the port.

## Done when

- On a computer without Java, developer tools or Minecraft, a player who signed in and owns the game gets from the launcher to a world.
- Two fresh runs give identical files, and a repeat run starts no Java.
- Stopping at any step, a full disk and a damaged jar each leave a working or repairable install.
- A check of the release finds no Minecraft class, texture, sound, text or exported table. It runs before every commit and release.
- Every plugin gives the same results in both clients.
