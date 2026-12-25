"""Build Kestrel's client plugins into out/plugins/client.

They need Rust's wasm32-unknown-unknown library. It is looked for in the normal
toolchain, or name a folder that has it with --sysroot.
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGET = "wasm32-unknown-unknown"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sysroot", type=Path)
    parser.add_argument("--out", type=Path, default=ROOT / "out/plugins/client")
    parser.add_argument("--source", type=Path, help="build this plugin only, and leave the others in --out alone")
    args = parser.parse_args()
    flags = ["--target", TARGET, "--edition", "2024", "-C", "panic=abort", "-C", "opt-level=s",
             "-C", "strip=symbols", "-D", "warnings", f"--remap-path-prefix={ROOT}=kestrel",
             f"--remap-path-prefix={Path.home()}=home"]
    if args.sysroot:
        flags += ["--sysroot", str(args.sysroot.resolve())]
    with tempfile.TemporaryDirectory() as made:
        made = Path(made)
        kit = made / "libkestrel_sdk.rlib"
        sdk = ["rustc", *flags, "--crate-type", "rlib", "--crate-name", "kestrel_sdk"]
        if subprocess.run([*sdk, str(ROOT / "crates/sdk/src/lib.rs"), "-o", str(kit)]).returncode:
            sys.exit(f"The plugin kit didn't build. It needs Rust's {TARGET} library.")

        def build(source):
            command = ["rustc", *flags, "--crate-type", "cdylib", "--extern", f"kestrel_sdk={kit}",
                       "-C", "link-arg=--max-memory=8388608", str(source), "-o", str(made / f"{source.stem}.wasm")]
            return source.stem, subprocess.run(command, capture_output=True, text=True)

        sources = [args.source.resolve()] if args.source else sorted((ROOT / "plugins/client").glob("*.rs"))
        with ThreadPoolExecutor(min(8, os.cpu_count() or 1)) as pool:
            done = list(pool.map(build, sources))
        failed = [(name, r.stderr) for name, r in done if r.returncode]
        for name, why in failed:
            print(f"{name}\n{why}")
        if failed:
            sys.exit(f"{len(failed)} of {len(done)} plugins didn't build. Nothing was replaced.")
        args.out.mkdir(parents=True, exist_ok=True)
        for old in [] if args.source else args.out.glob("*.wasm"):
            old.unlink()
        for name, _ in done:
            shutil.copy2(made / f"{name}.wasm", args.out)
    size = sum((args.out / f"{name}.wasm").stat().st_size for name, _ in done)
    print(f"{len(done)} plugin{'s' * (len(done) != 1)}, {size // 1024} KB, in {args.out}")


if __name__ == "__main__":
    main()
