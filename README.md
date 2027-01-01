<div align="center">
  <a href="https://github.com/connerglover/sparrow-client">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="branding/logo/sparrow-on-dark.svg" />
      <img src="branding/logo/sparrow-on-light.svg" width="495" alt="Sparrow" />
    </picture>
  </a>

  <br />

  <b>A free, open and private client for Minecraft 1.8.9 and soon 26.4.1, made for PvP, SkyBlock and people who like to change everything.</b>

  <p>
    <a href="https://github.com/connerglover/sparrow-client/actions/workflows/check.yml"><img src="https://img.shields.io/github/actions/workflow/status/connerglover/sparrow-client/check.yml?branch=main&style=flat-square&label=checks" alt="Checks" /></a>
    <a href="LICENSES/GPL-3.0-only.txt"><img src="https://img.shields.io/badge/license-GPL--3.0-bd5f31?style=flat-square" alt="License: GPL 3.0" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-bd5f31?style=flat-square" alt="Platforms: Windows, Linux and macOS" />
    <img src="https://img.shields.io/badge/Minecraft-1.8.9%20%7C%2026.4.1-bd5f31?style=flat-square" alt="Minecraft 1.8.9 and 26.4.1" />
  </p>

  <p>
    <a href="#-features">Features</a> •
    <a href="#-installation">Installation</a> •
    <a href="#-make-it-yours">Make it yours</a> •
    <a href="#-building">Building</a> •
    <a href="#-documentation">Documentation</a>
  </p>

  <img src=".github/assets/home.png" width="800" alt="Sparrow's launcher at sunset: a pixel bird carries a lantern over the hills" />
</div>

> [!IMPORTANT]
> Sparrow is still in development. There is only a first test version, from when it was called Kestrel. The code here on `main` still uses that name. The newest work, with the new name and Minecraft 26.4.1, is on the branch [`minecraft-26.4.1`](https://github.com/connerglover/sparrow-client/tree/minecraft-26.4.1). Playing needs a Microsoft account that owns Minecraft: Java Edition.

## ✨ Features

- **142 plugins**, from keystrokes, CPS and armor status to zoom, waypoints, old animations and a crosshair you draw yourself
- **Two versions of Minecraft** in one launcher: 1.8.9 for PvP, and 26.4.1 with plugins for [SkyBlock](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/docs/skyblock.md), which is still in the making
- **[Hypixel](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/docs/hypixel.md)** with menus in Sparrow's look for its lobby, Bed Wars, SkyWars and Duels
- **Five shaders** in one renderer, from Competitive, with nothing in the way, to Photoreal
- **Everything can be restyled**: the launcher, the menus and the HUD, with an editor that works on the running game
- **Profiles** with their own settings, look and plugins, which can switch by themselves for a world or server
- **Replays** with a free camera, a camera path and export to video
- **Skins, journal, screenshots and backups** without leaving the game
- **Import** from Minecraft, Lunar, Badlion, Feather, Prism, Modrinth and MultiMC, without changing them
- **Accessible**: screen readers, larger text, color help, controllers and less motion
- English, Deutsch, Español, Français and Português

**Private by design.** No ads, no tracking, no Sparrow account and nothing to buy. The launcher lists every connection it made, and looks for updates only when you ask it to.

| Plugins | Profiles |
| :---: | :---: |
| <img src=".github/assets/plugins.png" alt="The Plugins page with the settings of Zoom" /> | <img src=".github/assets/profiles.png" alt="The Profiles page" /> |

## 📦 Installation

Once there is a release with the new name, get it from [Releases](https://github.com/connerglover/sparrow-client/releases). Sparrow downloads the official game from Mojang, so you need to own Minecraft: Java Edition.

| System | Download | Good to know |
| --- | --- | --- |
| **Windows** 10 and 11 | `windows-x86_64-setup.exe` | For one user, without administrator rights |
| **Linux** | `linux-x86_64.AppImage` | Allow it to run as a program, then open it |
| **macOS** 11 and newer | `macos-universal.dmg` | Draws with Metal and runs without Rosetta on Apple silicon. Little tried on real Macs so far |
| **Other launchers** | `kestrel-VERSION.jar` | A Java agent for plain 1.8.9, for Prism and others ([how](docs/shipping.md#other-launchers)) |
| **Portable** | `-portable.zip` | Keeps everything in the folder you unpack |

In the game, Sparrow needs a graphics card with a Vulkan driver, or a Mac with Metal.

## 🎨 Make it yours

- [**Themes**](docs/themes.md): one text file describes every screen. Save it, and the launcher shows the change
- [**Plugins**](docs/plugins.md): small Rust programs that see only what they ask for. They can't open files, use the network, or move and click for you
- [**Shaders**](docs/shaders.md): packs in WGSL, with their own settings and presets

## 🔨 Building

Folders, programs and crates in the code still have the old name, Kestrel ([why](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/docs/shipping.md#the-name)).

You need [Rust](https://rustup.rs), Python 3.12 or newer and a Java development kit, version 9 or newer.

<details>
<summary><b>Extra packages on Linux</b></summary>

```bash
sudo apt install pkg-config libgl-dev libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev
```

</details>

```bash
rustup target add wasm32-unknown-unknown

# Build the plugins, the add-on and the launcher. The add-on is built against the official
# game, which comes from Mojang, and nothing of it ends up in there.
python tools/build-client-plugins.py
python mod/build.py --release
cargo run --release --locked -p kestrel-launcher
```

The [release workflow](.github/workflows/release.yml) builds every package and drafts a release for each version tag. [Packages and updates](docs/shipping.md) has the details.

| Folder | What is in it |
| --- | --- |
| `apps/launcher` | The launcher |
| `crates` | The renderer, theme language, editor, plugin system and accounts |
| `mod` | The Java add-on that brings Sparrow into the official 1.8.9 |
| Branch [`horizon-26.4.1`](https://github.com/connerglover/sparrow-client/tree/horizon-26.4.1) | The client for 26.4.1, a fork of Horizon |
| `plugins`, `shaders`, `themes` | What comes with Sparrow |

## 📚 Documentation

- [How Sparrow works in the game](docs/real-game.md), with what was tried and what wasn't
- [Minecraft 26.4.1](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/docs/minecraft-26.md), [SkyBlock](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/docs/skyblock.md) and [Hypixel](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/docs/hypixel.md)
- [Online Play's server](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/server/online/README.md): what it keeps and what it never does
- [Roadmap](TODO.md)
- [Design](docs/design.md) and [brand](branding/README.md)

## 🤝 Contributing

Bug reports and ideas are welcome in [Issues](https://github.com/connerglover/sparrow-client/issues). Before you send a change, run what the [checks](.github/workflows/check.yml) run. Never add files from Minecraft, pictures of the game or decompiled code.

## 📄 License

Sparrow is under the [GPL 3.0](LICENSES/GPL-3.0-only.txt). What plugins are built with is under [MIT](LICENSES/MIT.txt) or [Apache 2.0](LICENSES/Apache-2.0.txt), and the documentation under [CC BY-SA 4.0](LICENSES/CC-BY-SA-4.0.txt). The packages come with the licenses of everything in them.

Minecraft 26.4.1 in Sparrow, which is still in the making, is built on [Horizon](https://github.com/horizon-rust/horizon) by the Horizon project, under the [LGPL 3.0](https://github.com/horizon-rust/horizon/blob/main/LICENSE). The Horizon project has no part in Sparrow.

Sparrow is not an official Minecraft product. It is not approved by or associated with Mojang or Microsoft.
