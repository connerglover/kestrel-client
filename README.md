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
| Check the offline CLI | `cargo run --locked --manifest-path offline/Cargo.toml -p kestrel-cli -- status` |
| Start the [native review watcher](http://127.0.0.1:47891/) | `python -B tools/review/server.py` |
| Start the [offline dashboard](http://127.0.0.1:49819/) | `python -B offline/tools/dashboard/serve.py --background` |

Each workspace keeps its own local build products and evidence in ignored
`target/` and `out/` directories. Keep the local 1.8.9 reference under
`out/local-189/` in the main workspace.
