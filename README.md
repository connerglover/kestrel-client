<div align="center">
  <a href="https://github.com/connerglover/sparrow-client">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/media/readme/sparrow-on-dark.svg" />
      <img src="docs/media/readme/sparrow-on-light.svg" width="495" alt="Sparrow" />
    </picture>
  </a>

  <br />

  <b>The part of Sparrow that plays Minecraft 26.4.1. A fork of <a href="https://github.com/horizon-rust/horizon">Horizon</a>, a Minecraft client written in Rust.</b>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-LGPL--3.0-bd5f31?style=flat-square" alt="License: LGPL 3.0" /></a>
    <img src="https://img.shields.io/badge/Minecraft-26.4.1-bd5f31?style=flat-square" alt="Minecraft 26.4.1" />
  </p>

  <p>
    <a href="#-who-made-what">Who made what</a> •
    <a href="#-building">Building</a> •
    <a href="#-license">License</a>
  </p>
</div>

> [!IMPORTANT]
> This isn't Horizon. Get Horizon itself from [playhorizon.dev](https://playhorizon.dev), and don't ask the Horizon project for help with Sparrow: they have no part in it. Questions about Sparrow belong in [Sparrow's issues](https://github.com/connerglover/sparrow-client/issues).

## 🤝 Who made what

| Part | Made by |
| --- | --- |
| The rules of the game, worlds, network, saves, creatures and items | The [Horizon Team](https://github.com/horizon-rust/horizon) and [its contributors](https://github.com/horizon-rust/horizon/graphs/contributors) |
| HUD, menus, settings, plugins, shaders, Online Play and looks | [Sparrow](https://github.com/connerglover/sparrow-client/tree/minecraft-26.4.1) |
| What joins them: `crates/kestrel`, `crates/kestrel-seam` and the files that begin with `kestrel` | Sparrow |

Horizon's mod loader, cosmetics, friends and online services are left out. [What works and what was tried](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/docs/minecraft-26.md) is in Sparrow's own folder. The code still has Sparrow's old name, Kestrel.

## 🔨 Building

It needs Sparrow's code in the folder `kestrel`, on the branch `minecraft-26.4.1`:

```bash
git clone -b horizon-26.4.1 https://github.com/connerglover/sparrow-client sparrow-horizon
cd sparrow-horizon
git clone -b minecraft-26.4.1 https://github.com/connerglover/sparrow-client kestrel
cargo build --release -p horizon-game -p horizon-prepare
```

No files of Minecraft are in here. The player's computer makes them from the game it downloads from Mojang. The other documents in this folder are Horizon's and describe Horizon.

## 📄 License

Horizon is under the [GNU LGPL, version 3 or later](LICENSE). Code from before its move from MIT stays available under the [MIT licence](LICENSES/MIT.txt). Dependencies keep their own, see the [notices](THIRD_PARTY_NOTICES.md). Sparrow's code is under the [GPL 3.0](https://github.com/connerglover/sparrow-client/blob/minecraft-26.4.1/LICENSES/GPL-3.0-only.txt).

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT. Minecraft is a trademark of Mojang Synergies AB.
