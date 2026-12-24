# Kestrel

**Local play.** The private offline game lives outside this repository, in `../minecraft-1.8.9-rust/rust-port` on the owner's machine. Its [scope and verification](docs/matrix.md#source-based-offline-play) are separate from the public workspace.

| Folder | Contents |
| --- | --- |
| `apps/launcher` | The [launcher](docs/themes.md) |
| `crates/` | Theme engine, in-game menus, [renderer](docs/shaders.md), plugin system and shared parts |
| `mod/` | The add-on that puts Kestrel into the [original game](docs/real-game.md) |
| `themes/`, `shaders/`, `plugins/` | What ships with Kestrel |
| `docs/`, `tools/` | Guides and checks |
| `out/` | Temporary results. Git ignores it |

Start with the [roadmap](TODO.md), [acceptance ledger](docs/matrix.md) and
[design](docs/design.md).

| From the repository root | Command |
| --- | --- |
| Build everything | `cargo build --workspace --locked` |
| Open the [launcher](docs/themes.md) | `cargo run --release --locked --offline -p kestrel-launcher` |
| Build the [add-on](docs/real-game.md#build-it) | `python -B mod/build.py --game FOLDER --release` |

The earlier client viewer, Studio, offline tools and HTML previews were removed
on 2026-12-23. They are in git up to `b4d0f9f`.

Keep the local 1.8.9 reference under `out/local-189/`. The owner handles its
terms and startup.
