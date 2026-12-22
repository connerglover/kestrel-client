# Kestrel

**Local play.** The private offline game lives under ignored `rust-port` on the owner's machine. Its [scope and verification](docs/matrix.md#source-based-offline-play) are separate from the public workspace. The independent client is a read-only diagnostic observer. Studio scenes, shader studies and the HTML walkthrough are previews.

| Folder | Contents |
| --- | --- |
| `apps/launcher` | The [launcher](docs/themes.md) |
| `crates/` | Theme engine, in-game menus, [renderer](docs/shaders.md), plugin system and shared parts |
| `mod/` | The add-on that puts Kestrel into the [original game](docs/real-game.md) |
| `themes/`, `shaders/`, `plugins/` | What ships with Kestrel |
| `rust-port/` | The private game build. Git ignores it |
| `docs/`, `tools/` | Guides, checks and review tools |
| `archive/` | Earlier client viewer, Studio, networking, HTML drafts and [offline tools](archive/offline/README.md) |
| `out/` | Temporary results. Git ignores it |

`cargo build` skips the archive. Add `--workspace` to include it. The offline
tools are a separate workspace. Run their commands from `archive/offline/`.
Start with the [roadmap](TODO.md), [acceptance ledger](docs/matrix.md) and
[design](docs/design.md).

| From the repository root | Command |
| --- | --- |
| Build everything | `cargo build --workspace --locked` |
| Open the [launcher](docs/themes.md) | `cargo run --release --locked --offline -p kestrel-launcher` |
| Build the [add-on](docs/real-game.md#build-it) | `python -B mod/build.py --game FOLDER --release` |
| Open the native viewer as Guest for one launch | `cargo run --locked --offline -p kestrel-client -- --sample --guest` |
| List [local players](tools/distribution/README.md#choose-an-offline-player) | `cargo run --locked --offline -p kestrel-client -- accounts list` |
| Open the viewer with the selected player | `cargo run --locked --offline -p kestrel-client -- --sample` |
| Inspect the prepared 1.8.9 server files offline | `cargo run --locked --offline -p kestrel-client --bin kestrel-reference-check` |
| Build the self-contained HTML walkthrough | `python -B tools/review/bundle_workspace.py` |
| Run the [local HTML draft](http://127.0.0.1:47893/) | `python -B tools/review/bundle_workspace.py --serve` |
| Check the isolated GPUI adapter from cached dependencies | `python -B tools/review/check_gpui.py` |
| Check the offline CLI | `cargo run --locked --manifest-path archive/offline/Cargo.toml -p kestrel-cli -- status` |
| Start the [native review watcher](http://127.0.0.1:47891/) | `python -B tools/review/server.py` |
| Start the [offline dashboard](http://127.0.0.1:49819/) | `python -B archive/offline/tools/dashboard/serve.py --background` |

The native viewer uses local names and per-player field of view. To carry them
to a fresh build, close the viewer and copy the private `offline-accounts.json`
beside the new executable only if there is no existing player list there.
Guest needs no file. Local players cannot sign in to servers.

Open `out/Kestrel-preview.html` directly for the offline walkthrough. The
[source draft](archive/prototypes/workspace.html) also works with the adjacent files.
Choose **Customize → Reset → Apply** for the neutral Slate default. Choose
**Twilight** for the earlier colorful version. Use **Ctrl+K** to find a screen.
**Play** opens the sample menus. The preview uses local browser storage and
sample data. It does not sign in, connect to a game server or run plugins.
**Offline preview** on Home opens the first-run and HUD shortcuts.

Each workspace keeps its own local build products and evidence in ignored
`target/` and `out/` directories. Keep the local 1.8.9 reference under
`out/local-189/` in the main workspace. The [offline reference check](docs/matrix.md#browser-callback-and-reference-check)
reads the server archive, logging XML and selected properties in the prepared
server directory. It cannot verify a live instance or authorize a connection.
The owner handles terms and startup.
