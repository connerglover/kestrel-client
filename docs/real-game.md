# Kestrel in the original game

The launcher's **Minecraft 1.8.9** build is Mojang's own game with Kestrel added. It is the place to try menus, HUD, plugins and themes before they reach the private Rust game. Both use the same crates, so nothing is written twice.

## How it works

1. `crates/stock` downloads the game, its libraries, sounds and Java 8 from Mojang into the launcher's `minecraft` folder. Every file has a known SHA-1 and size, and the version list itself is pinned. Matching files from another launcher on the computer are copied instead of downloaded.
2. The game starts with Kestrel's add-on (`mod/`). As two of the game's classes load, the add-on inserts one call into each: one when a screen opens, one when a frame is finished. The files on disk stay as Mojang made them.
3. The add-on loads `crates/bridge`, which opens Vulkan on the same graphics card. The game's OpenGL picture and Kestrel's drawing share graphics memory, so nothing is copied through the processor.

If any part fails, Kestrel turns itself off, writes the reason to the log and the plain game carries on.

## What works

The pause menu and its settings, the HUD, the FPS and keystrokes plugins, and themes. **Minecraft menu** opens the game's own pause menu for everything else. The world is still drawn by Minecraft, so shader choices are hidden. Only Windows can share pictures so far.

## Rules

- Never commit or ship anything from Minecraft, including renamed or decompiled classes. `mod/build.py` keeps those in ignored `out/mod/tools`. The finished add-on holds Kestrel's classes and [ASM](../mod/ASM-LICENSE.txt).
- The download only connects to the Mojang hosts listed at the top of `crates/stock/src/fetch.rs`.
- Releases can't start the game until Microsoft sign-in exists. The `unsigned` feature starts it as a local player for development. Signed-in servers refuse such a player.
- The game's folder is `minecraft/game`. Kestrel doesn't change worlds or settings of other launchers.

## Build it

Play once so the game is downloaded, or run `cargo run -p kestrel-stock --example start --features unsigned -- FOLDER`. You also need a Java development kit, 9 or newer. Then:

```
python -B mod/build.py --game FOLDER --release
cargo run --release -p kestrel-launcher --features unsigned
```

Add `--trial` to the first command for a build that tests itself. Start the game with `-Dkestrel.trial=FOLDER`. It makes a world off-screen, saves pictures of the HUD and menu, prints frame times and quits.
