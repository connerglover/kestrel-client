# Packages and updates

Nothing has been published. This is how Kestrel becomes something to install, and how it replaces itself.

## Make a package

```
python -B tools/pack.py build --game FOLDER
```

FOLDER is where Kestrel installed the official game. `cargo run -p kestrel-stock --example get -- FOLDER` gets one from Mojang without starting it. The add-on is built against it, and nothing of it is packed. Results are in `out/pack`:

| File | For |
|---|---|
| `kestrel-VERSION-SYSTEM.zip` | The updater, and people who want a plain folder. On Linux `install.sh` puts it in the applications, and `install.sh --remove` takes it away |
| `kestrel-VERSION-SYSTEM-portable.zip` | A folder that keeps everything in `data` beside the program, because `portable.txt` is there. A sign-in still belongs to one Windows user or one Linux keyring |
| `kestrel-VERSION-windows-x86_64-setup.exe` | An installer for one user, without administrator rights. It needs [NSIS](https://nsis.sourceforge.io) to build |

Uninstalling leaves profiles, worlds and settings alone and says where they are. Packages are refused when they name a folder of the computer that built them, or when the add-on holds the test program or classes of others. `licenses/third-party.txt` has the licenses of every library. Add `--target x86_64-pc-windows-gnu` to build for Windows on Linux, with MinGW.

GitHub runs the checks for every push (`.github/workflows/check.yml`). Packages are built when someone starts Pack by hand (`pack.yml`). They stay with that run for two weeks and aren't released.

## Updates

1. `python -B tools/pack.py key FILE` makes the key once. Whoever has this file can replace everyone's Kestrel, so keep it off GitHub and keep a copy somewhere safe. If it is lost, players have to get the next version by hand.
2. Build with `KESTREL_UPDATES` (the address of `updates.json`) and `KESTREL_UPDATE_KEY` (what the command printed). On GitHub both are variables of the repository. A build without them has no updates, and says so. `KESTREL_DISCORD` is the number of Kestrel's app on Discord, for the plugin Discord status. Without it each player enters one.
3. Put the packages of every system and the older `updates.json` in `out/pack`, and run `python -B tools/pack.py list --key FILE --note "What is new"`. `--test` marks a test version.
4. Upload the plain packages, `updates.json` and `updates.json.sig` to the same folder of that address.

The launcher only looks when the player asks, or when it opens if they turned that on. It never gets or uses a version by itself. `apps/launcher/src/update.rs` has the details:

- The list has to carry the key's signature, and a package the SHA-256 that the list names. A package can't touch the player's data.
- A new version waits in `next` beside the program. Restarting swaps it with the old one, which stays in `before`. Settings offer to change back at any time.
- The old version waits until the new one shows its window. If that closes before, the old one comes back and says so. The same happens when two starts were cut off, and a swap that was cut off is undone.

Tried on 2026-12-25 with packages built here and a list in a local folder. On Linux: updating, a version that quits at once, changing back by hand, installing and removing. The Windows build under Wine: the installer's window, installing, being refused while Kestrel is open, updating and uninstalling. Not tried: Windows itself, a list on the internet, GitHub's machines, a Mac, and Linux systems other than Ubuntu 24.04.

On 2026-12-25 the package was also installed on Linux into an empty home folder. The first setup opened in a real window, and removing it left only the player's data. No file of Minecraft was in it.

Before shipping, `cargo audit` compares `Cargo.lock` with the list of known security problems. On 2026-12-25 it found one, in the library that checks the signature of updates (RUSTSEC-2026-0620). The version with the fix is in use since then. Four warnings are left: `ttf-parser`, `zbus_names`, `zvariant` and `zvariant_derive` aren't maintained anymore, and have no known problem. This looks only at Rust libraries, and isn't a review of Kestrel's own code.

Windows warns about installers without a certificate that people pay for. Kestrel has none.
