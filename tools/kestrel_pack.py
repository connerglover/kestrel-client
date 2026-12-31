"""Collects what Sparrow's launcher needs to start this build, into .local/kestrel-26.4.1.

The launcher finds the build by its program's name. Beside it are the program that prepares
Minecraft's files on the player's computer and what that one reads: only Horizon's own code,
never a file of Minecraft. Run it after:

    cargo build --release -p horizon-game -p horizon-prepare
    target/release/horizon-prepare compile-exporters
"""

import argparse
import json
import pathlib
import shutil
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PARITY = pathlib.Path("mods/horizon/src/test/java/dev/horizonlab/parity")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--profile", default="release")
    options = parser.parse_args()
    built = ROOT / "target" / options.profile
    end = ".exe" if sys.platform == "win32" else ""
    version = json.loads((ROOT / "research-lock.json").read_text("utf-8"))["minecraft"]["version"]
    bundles = [p for p in (ROOT / ".local/exporters").glob("*/manifest.json")]
    if not bundles:
        sys.exit("Run horizon-prepare compile-exporters first.")
    bundle = max(bundles, key=lambda p: p.stat().st_mtime).parent
    out = ROOT / ".local" / f"kestrel-{version}"
    # Preparing leaves a `.local` here that is worth keeping, so only replace what comes from us.
    out.mkdir(parents=True, exist_ok=True)
    shutil.copy2(built / f"horizon-client{end}", out / f"kestrel-{version}{end}")
    shutil.copy2(built / f"horizon-prepare{end}", out / f"horizon-prepare{end}")
    for name in ["research-lock.json", "LICENSE"]:
        shutil.copy2(ROOT / name, out / name)
    # Sparrow's part is under the GPL, Horizon's under the LGPL, and both build on others.
    shutil.rmtree(out / "licenses", ignore_errors=True)
    shutil.copytree(ROOT / "LICENSES", out / "licenses")
    shutil.copy2(ROOT / "THIRD_PARTY_NOTICES.md", out / "licenses")
    shutil.copy2(ROOT / "kestrel/LICENSES/GPL-3.0-only.txt", out / "licenses")
    shutil.copy2(ROOT / "kestrel/crates/sky/data/LICENSE-Odin", out / "licenses/Odin.txt")
    for name in ["server", "client"]:
        shutil.rmtree(out / "exporters" / name, ignore_errors=True)
        shutil.copytree(bundle / name, out / "exporters" / name)
    shutil.copy2(bundle / "manifest.json", out / "exporters/manifest.json")
    shutil.rmtree(out / "mods", ignore_errors=True)
    shutil.copytree(ROOT / PARITY, out / PARITY, ignore=lambda _, names: [
        n for n in names if "." in n and not n.endswith(".java")
    ])
    print(out)


main()
