# Kestrel
Read Kestrel-Goal.md in full, TODO.md, docs/matrix.md and git status before resuming. The owner explicitly requested the in-place reset of minecraft-client. It is done. Work in this checkout only. Never import a client or recreate Minecraft. Use documented, authorized interfaces only. Native Rust, no JVM, no emulation. Gameplay and credentials stay unavailable until positively verified.

Stage 0 is active. Finish the integrated research gate before production code. Keep local HTML alternatives ahead of each native UI and record actual owner approval. No scanning, publishing, account use or desktop interference. Use headless tests. Observe brief §2.6 before Windows UI interaction.

After workspace creation use cargo fmt --all -- --check, cargo clippy --workspace --all-targets --locked -- -D warnings, cargo test --workspace --locked and cargo build --workspace --locked. Record real results and failures in TODO.md. Build artifacts and raw reports belong in out/ or target/. Run cargo audit with the locked dependency graph. Update the matrix only with traceable proof.
