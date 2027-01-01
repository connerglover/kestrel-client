# Packages and updates

The first test version, 0.1.0-dev.1, was published on 2026-12-27. This is how Sparrow becomes something to install, and how it replaces itself.

## The name

Sparrow was called Kestrel until 2026-12-30. The owner changed it, because other Minecraft projects have that name and one of them makes cheats. Only what people read is new. These keep the old name on purpose, so that nobody loses anything:

- The folder with worlds, profiles and settings, the folder of the program, and the entries of the sign-in.
- The program `kestrel-launcher`. The packages begin with `sparrow-` since 2027-01-01, and the repository is `sparrow-client`. GitHub sends the old addresses on, also the one for updates.
- The crates, the Java package, the ids in saved files and the variables for a build.
- The Microsoft Store's package. Its name has to be reserved in Partner Center first, then `tools/msix` and the variable `KESTREL_STORE_SHOWN` can follow.

What only the owner can change: the name of the app that Microsoft shows at the sign-in, the app at Discord that shows what someone plays, and the Store's page.

## Release a version

1. Change `version` in `Cargo.toml`, run `cargo check` so that `Cargo.lock` follows, commit, and push `main`.
2. `git tag v0.1.0` with that version, and push the tag. Nothing is packaged before that: a push to `main` only runs the checks. Starting **Release** by hand on `main` first makes the tag faster, since it keeps what it compiled and the tag only compiles what changed since.
3. [release.yml](../.github/workflows/release.yml) builds everything on GitHub's machines and drafts a release with all of it. A version with a `-`, such as `0.1.0-beta.1`, is marked as a test version. The workflow stops if the tag and `Cargo.toml` differ.
4. The same run then installs and opens the Windows and Mac packages. Wait until it is green. Read the draft on GitHub, write what is new, and publish it. Until then only people who can change the repository see it.
5. For Windows, send the MSIX of that run (`for-the-microsoft-store`) to the Store.

Start **Release** by hand under Actions to build everything without a release. The packages stay with that run for two weeks.

## Packages

| File | For |
|---|---|
| `sparrow-VERSION-windows-x86_64-setup.exe` | An installer for one user, without administrator rights. It needs [NSIS](https://nsis.sourceforge.io) to build |
| `sparrow-VERSION-windows-x86_64.msix` | The Microsoft Store, which signs it. Windows refuses it before that, so take it out of the draft before you publish. It needs the Windows SDK to build |
| `sparrow-VERSION-linux-x86_64.AppImage` | One file for most Linux systems from 2022 on. It needs `mksquashfs` to build |
| `sparrow-VERSION-macos-universal.dmg` | A disk image for Macs with Apple's or Intel's processor. It can only be built on a Mac, with `dmgbuild` 1.6.7 or newer, since older ones lose the picture of the window |
| `sparrow-VERSION.jar` | [Other launchers](#other-launchers), on every system. `pack.py jar` makes it out of the zips for Windows, Linux and the Mac |
| `sparrow-VERSION-SYSTEM-portable.zip` | A folder that keeps everything in `data` beside the program, because `portable.txt` is there. That file works beside an AppImage too. A sign-in still belongs to one user of one computer |
| `sparrow-VERSION-SYSTEM.zip` | The updater, on Windows and Linux. On Linux `install.sh` puts it in the applications, and `install.sh --remove` takes it away |

```
python -B tools/pack.py build
```

makes all of them for the system it runs on, in `out/pack`. The add-on is built against the official game, which comes from Mojang into `out/mod/game`, and nothing of it is packed. Add `--target x86_64-pc-windows-gnu` to build for Windows on Linux, with MinGW and without the MSIX.

Uninstalling leaves profiles, worlds and settings alone. Windows usually deletes what an MSIX wrote, so its manifest asks for that to be off (`unvirtualizedResources`), which the Store has to approve. Packages are refused when they name a folder of the computer that built them, or when the add-on holds the test program or classes of others. `licenses/third-party.txt` has the licenses of every library.

The window of the disk image is drawn by the launcher, from [tools/dmg/theme.kui](../tools/dmg/theme.kui).

**On a Mac, Sparrow draws with Metal** and shares its pictures with the game through the system's surfaces ([how, and what was tried](real-game.md#on-a-mac)). On Apple's processors the launcher gets Java from Azul and LWJGL from GitHub instead of Mojang's, which are made for Intel, so nothing needs Rosetta.

## Other launchers

`sparrow-VERSION.jar` adds Sparrow to Minecraft 1.8.9 in a launcher that isn't Sparrow's. It is a Java agent and not a Forge mod, so it doesn't go into the `mods` folder. It is made for the plain game, without Forge or OptiFine.

- **Prism Launcher:** edit an instance with 1.8.9, open Version, choose Add Agents and pick the jar.
- **Any other launcher:** add `-javaagent:/full/path/to/sparrow-VERSION.jar` to the Java arguments, in quotes if the path has spaces.

At the first start it unpacks its library and plugins into `kestrel addon` in the game's folder, and a newer version replaces them. Profiles, sign-in, updates and starting into a world belong to Sparrow's launcher, so they are missing there.

Tried on 2026-12-26 on Windows: the game with nothing but this jar as its agent, a second start, and a newer jar in place of an older one. Not tried: Prism itself, Linux and a Mac.

## Signing

Everything here is optional. Without it the packages are still built, and the run says what is missing. Variables and secrets are in the repository's settings, under Secrets and variables, Actions.

| For | Kind | Name | What |
|---|---|---|---|
| Mac | Secret | `MAC_CERTIFICATE` | A **Developer ID Application** certificate with its private key, exported from Keychain Access as .p12, then `base64 -i FILE`. A certificate for iPhone apps doesn't work |
| | Secret | `MAC_CERTIFICATE_PASSWORD` | The password of that file |
| | Secret | `MAC_NOTARY_KEY` | The text of the .p8 file of a team key from App Store Connect, Users and Access, Integrations |
| | Secret | `MAC_NOTARY_ID`, `MAC_NOTARY_ISSUER` | Its Key ID and the Issuer ID above the list |
| Store | Variable | `KESTREL_STORE_NAME`, `KESTREL_STORE_PUBLISHER`, `KESTREL_STORE_SHOWN` | Package/Identity/Name, Package/Identity/Publisher and PublisherDisplayName, from the app's Product identity page in Partner Center. The names in `tools/msix/AppxManifest.xml` have to be the one reserved there, Sparrow Client |
| Updates | Variable | `KESTREL_UPDATE_KEY` | What `pack.py key` prints |
| | Secret | `KESTREL_SIGNING_KEY` | The text of the file that it makes |
| Discord | Variable | `KESTREL_DISCORD` | The number of Sparrow's app on Discord, for the plugin Discord status. Without it each player enters one |

The first submission to the Store, 0.1.0-dev.1, went in on 2026-12-27 and passed the same day, including `runFullTrust` and `unvirtualizedResources`. It is free, only the owner's own group can see it, and it is in the Store since the same day. Nobody has installed it from there yet. The listing is in English only.

The Store also asks for a privacy policy, which is [PRIVACY.md](../PRIVACY.md). Change it together with the page Privacy in `themes/kestrel/theme.kui`.

The Mac's secrets are only used for tags, and when **Release** is started by hand with `sign` on. That tries Apple's certificate and check without keeping the Mac's packages. The Windows installer has no certificate, so Windows warns about it.

**How long it takes.** Before 2026-12-26 a release took 18 minutes. Now each system's packages go into the draft as soon as they are made. When **Release** ran by hand on `main` before the tag, that is about half a minute for Linux and one minute for Windows and the Mac, measured that day with v0.1.0-dev.1. The Mac's share is mostly Apple's check. Code that changed since that run has to be compiled first, and after a new Rust or `Cargo.lock` everything, which takes up to 8 minutes. GitHub sometimes also makes Macs wait.

## Updates

`python -B tools/pack.py key FILE` makes the key once. Whoever has this file can replace everyone's Sparrow, so keep a copy somewhere safe and offline. If it is lost, players have to get the next version by hand. A build without `KESTREL_UPDATE_KEY` has no updates, and says so.

With both parts of the key on GitHub, the workflow signs the list of versions and puts it in the release. Publishing the release starts [offer.yml](../.github/workflows/offer.yml), which copies the list to a release that is always called `updates`. The launcher looks there, and offers test versions only to players who turned them on. Leave that release alone: without it nobody finds a new version. To take a version back, put the `updates.json` and `updates.json.sig` of the version before it there.

0.1.0-dev.1 still asks for `releases/latest/download/updates.json`. GitHub leaves test versions out of that address, so its players have to get the next test version by hand. They are offered the first normal version. The new way hasn't run on GitHub yet, which needs the next release.

Keeping the key on GitHub is easier and less safe: someone who takes over the account could sign too. To keep it off GitHub, leave out the secret, download the draft's packages into `out/pack`, run `python -B tools/pack.py list --key FILE --note "What is new"`, and add `updates.json` and `updates.json.sig` to the draft before you publish it. Put the `updates.json` of the release `updates` into `out/pack` first to keep the older versions, and add `--at https://github.com/OWNER/REPOSITORY/releases/download/TAG/`, since the packages aren't beside the list.

The Store updates the MSIX. On a Mac, players get the new disk image themselves.

The launcher only looks when the player asks, or when it opens if they turned that on. It never gets or uses a version by itself. `apps/launcher/src/update.rs` has the details:

- The list has to carry the key's signature, and a package the SHA-256 that the list names. A package can't touch the player's data.
- A new version waits in `next` beside the program, and beside an AppImage in the folder `.kestrel-update`. Restarting swaps it with the old one, which stays in `before`. Settings offer to change back at any time.
- The old version waits until the new one shows its window. If that closes before, the old one comes back and says so. The same happens when two starts were cut off, and a swap that was cut off is undone.

Tried on 2026-12-25 with packages built here and a list in a local folder. On Linux: updating, a version that quits at once, changing back by hand, installing and removing. The Windows build under Wine: the installer's window, installing, being refused while Sparrow is open, updating and uninstalling. Not tried: Windows itself, a list on the internet, GitHub's machines, a Mac, and Linux systems other than Ubuntu 24.04.

On 2026-12-25 the package was also installed on Linux into an empty home folder. The first setup opened in a real window, and removing it left only the player's data. No file of Minecraft was in it.

Before shipping, `cargo audit` compares `Cargo.lock` with the list of known security problems. On 2026-12-25 it found one, in the library that checks the signature of updates (RUSTSEC-2026-0620). The version with the fix is in use since then. Four warnings are left: `ttf-parser`, `zbus_names`, `zvariant` and `zvariant_derive` aren't maintained anymore, and have no known problem. This looks only at Rust libraries, and isn't a review of Sparrow's own code.

On 2026-12-25 GitHub's machines tried the packages: Windows installed, opened and removed the MSIX, signed with a certificate only that machine trusts, and what was in the data folder stayed. A Mac with an Apple processor opened the disk image and the launcher from it, and the signature was valid but not Apple's. An offline game was started from the AppImage on the test machine, and the AppImage updated and went back to the old version when the new one was broken. Later that day the app and the disk image were signed with the Developer ID certificate, Apple accepted both, and macOS there accepted the app as notarized. On 2026-12-27 the owner couldn't click anything in the launcher on a Mac. Real clicks on GitHub's Mac did nothing in the old version either, and work since the launcher stopped asking on every frame whether its window fills the screen: Plugins, Settings, Home, maximizing, restoring and Close. The owner confirmed it on their Mac. Every Mac package now has to close by a click before the run is green. Not tried: the Store, downloading the signed app on someone's own Mac, an Intel Mac, and playing on Windows or a Mac from these packages.
