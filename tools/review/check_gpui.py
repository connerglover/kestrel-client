"""Build the isolated launcher compatibility check from the local Rust cache."""
from pathlib import Path
from subprocess import run


def main():
    root = Path(__file__).resolve().parents[2]
    work = root / "out" / "gpui-slate-022"
    work.mkdir(parents=True, exist_ok=True)
    if work.resolve() != work:
        raise ValueError("Redirected probe directory")
    manifest = work / "Cargo.toml"
    if manifest.is_symlink():
        raise ValueError("Redirected manifest")
    manifest.write_text("""[workspace]
[package]
name = "kestrel-launcher-check"
edition = "2024"
version = "0.0.0"
publish = false

[dependencies]
gpui = { version = "=0.2.2", default-features = false }
kestrel-styles = { path = "../../crates/styles" }

[[test]]
name = "slate"
path = "../../tools/review/gpui_probe.rs"

[profile.dev]
debug = 0
""", encoding="utf-8")
    if not (work / "Cargo.lock").exists():
        run(["cargo", "generate-lockfile", "--offline"], cwd=work, check=True)
    run(["cargo", "test", "--locked", "--offline", "--test", "slate"], cwd=work, check=True)


if __name__ == "__main__":
    main()
