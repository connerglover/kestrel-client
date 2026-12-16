# Kestrel

Work only in this independent repository. Read Kestrel-Goal.md, TODO.md and docs/matrix.md before resuming. Preserve local changes. Keep the lead on the critical path. Update the ledger with real evidence. Recheck git status before staging specific files. Do not publish.

Research and integration gates are in docs/design.md. Preserve independent original Rust code. No proprietary game code, game recreation, credential access, server activity or imported client history. No plugin authority over gameplay. No unapproved native UI. Review HTML first. Headless tests preferred. Guard Windows cursor images per brief §2.6. State explicitly when game host, service permissions, platform tests or approvals are unavailable.

After workspace initialization run cargo fmt --all -- --check, cargo clippy --workspace --all-targets --locked -- -D warnings, cargo test --workspace --locked and cargo build --workspace --locked. Audit dependencies and release artifacts separately. Keep diagnostic data out of Git under out/.
