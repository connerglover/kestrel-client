# Kestrel

The [native client](Cargo.toml) is the main workspace. Start with the
[current roadmap](TODO.md), [acceptance ledger](docs/matrix.md) and
[design](docs/design.md). Its applications live in `apps/` and its shared
Rust packages live in `crates/`.

The [offline tools](offline/README.md) preserve the earlier profile editor,
display diagnostics, research, prototypes and dashboard from the
`minecraft-client` checkout. They use a separate Cargo manifest and lockfile
because the two workspaces define different runtime and SDK packages.
Run their documented commands from `offline/`. Their historical ledger and
offscreen results do not establish gameplay compatibility for the main client.

| From the repository root | Command |
| --- | --- |
| Build the native workspace | `cargo build --workspace --locked` |
| Inspect the prepared 1.8.9 server files offline | `cargo run --locked --offline -p kestrel-client --bin kestrel-reference-check` |
| Build the self-contained HTML walkthrough | `python -B tools/review/bundle_workspace.py` |
| Run the [local HTML draft](http://127.0.0.1:47893/) | `python -B tools/review/bundle_workspace.py --serve` |
| Check the isolated GPUI adapter from cached dependencies | `python -B tools/review/check_gpui.py` |
| Check the offline CLI | `cargo run --locked --manifest-path offline/Cargo.toml -p kestrel-cli -- status` |
| Start the [native review watcher](http://127.0.0.1:47891/) | `python -B tools/review/server.py` |
| Start the [offline dashboard](http://127.0.0.1:49819/) | `python -B offline/tools/dashboard/serve.py --background` |

Open `out/Kestrel-preview.html` directly for the offline walkthrough. The
[source draft](prototypes/workspace.html) also works with the adjacent files.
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
