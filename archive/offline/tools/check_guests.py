"""Compare a receipt-bound Windows CLI ZIP with local Rust guest outputs.

Uses offline Cargo metadata and trees in a trusted checkout. No build,
extraction or guest execution. Matching bytes do not attest source, sysroot,
build script behavior, Wasm validity or distribution rights.
"""

import argparse
from hashlib import sha256
from io import BytesIO
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tomllib
from zipfile import BadZipFile, ZipFile

if __package__:
    from . import notices, package_dev, verify_dev, verify_receipt
else:
    import notices
    import package_dev
    import verify_dev
    import verify_receipt


require = verify_dev.require
HEADER = b"\0asm\x01\0\0\0"
GUESTS = ("fps.wasm", "keys.wasm")
LIMIT = 2 * 1024 * 1024
MEMBERS = {"kestrel-fps": "plugins/fps", "kestrel-keys": "plugins/keys",
           "kestrel-sdk": "crates/sdk"}


def check_graph(metadata):
    """Check declarations, including inactive target and optional edges."""
    root = package_dev.ROOT
    for name, folder in MEMBERS.items():
        matches = [p for p in metadata["packages"] if p["name"] == name]
        require(len(matches) == 1, f"Missing or ambiguous guest package {name}")
        pkg = matches[0]
        require(pkg["source"] is None and Path(pkg["manifest_path"]) == root / folder / "Cargo.toml",
                f"Unexpected source for {name}")
        kinds = {k for target in pkg["targets"] for k in target["kind"]}
        require(not kinds.intersection({"custom-build", "proc-macro"}), f"Build hook in {name}")
        deps = [d for d in pkg["dependencies"] if d["kind"] != "dev"]
        if name == "kestrel-sdk":
            require(not deps, "SDK gained a normal or build dependency")
            continue
        require(len(deps) == 1, f"Expected only a local SDK dependency in {name}")
        dep = deps[0]
        require(dep["name"] == "kestrel-sdk" and dep["kind"] is None and dep["source"] is None
                and not dep["optional"] and dep["target"] is None
                and dep.get("path") and Path(dep["path"]) == root / "crates/sdk",
                f"Unexpected SDK dependency in {name}")


def read_guest(path):
    with package_dev.local_reader(path) as stream:
        info = os.fstat(stream.fileno())
        require(info.st_nlink == 1 and len(HEADER) < info.st_size <= LIMIT,
                f"Unexpected links or length for {path.name}")
        data = stream.read(LIMIT + 1)
        after = package_dev.local_stat(path)
        require(os.path.samestat(info, after) and len(data) == info.st_size == after.st_size
                and info.st_mtime_ns == after.st_mtime_ns, "Guest changed while reading")
        require(data.startswith(HEADER), f"Expected a core Wasm header in {path.name}")
        return data


def check_artifacts(exe):
    """Allow duplicate identical outputs, never choose by timestamp."""
    build = package_dev.ROOT / "target/debug/build"
    package_dev.local_stat(build, directory=True)
    pair = None
    for folder in build.iterdir():
        if not re.fullmatch("kestrel-cli-[0-9a-f]{16}", folder.name):
            continue
        out = folder / "out"
        package_dev.local_stat(folder, directory=True)
        try:
            package_dev.local_stat(out, directory=True)
        except FileNotFoundError:
            continue
        found = {p.name for p in out.iterdir() if p.name in GUESTS}
        if not found:
            continue
        require(found == set(GUESTS), "Incomplete guest pair in CLI build output")
        candidate = {name: read_guest(out / name) for name in GUESTS}
        require(pair is None or pair == candidate, "Local guest builds disagree")
        pair = candidate
    require(pair is not None, "No local CLI guest output pair")
    require(len(set(pair.values())) == 2 and exe.count(HEADER) == 2,
            "Expected two distinct guest modules and two Wasm v1 markers")
    ranges = []
    for name, data in pair.items():
        offset = exe.find(data)
        require(offset >= 0 and exe.find(data, offset + 1) < 0,
                f"Expected exactly one byte match for {name}")
        ranges.append((offset, offset + len(data)))
    first, second = sorted(ranges)
    require(first[1] <= second[0], "Guest byte ranges overlap")
    return {name: sha256(data).hexdigest() for name, data in pair.items()}


def cargo(command, *args):
    return subprocess.check_output(["cargo", command, "--offline", "--locked", *args],
                                   cwd=package_dev.ROOT)


def check_dependencies(lock, report):
    # build.rs runs rustc directly. The Windows Cargo tree does not see these
    # guest inputs. Check both their independent manifests and target trees.
    metadata = json.loads(cargo("metadata", "--format-version", "1", "--no-deps"))
    check_graph(metadata)
    for name in MEMBERS:
        tree = cargo("tree", "-p", name, "--target", "wasm32-unknown-unknown",
                     "--edges", "normal,build", "--color", "never",
                     "--prefix", "none", "--format", "{p}").decode()
        actual = {line.split()[0] for line in tree.splitlines() if line.strip()}
        require(actual == {name, "kestrel-sdk"}, f"Unexpected active Wasm tree for {name}")

    windows = json.loads(cargo("metadata", "--format-version", "1",
                               "--filter-platform", notices.TARGET))
    checksums = {(p["name"], p["version"], p.get("source")): p.get("checksum")
                 for p in tomllib.loads(lock.decode())["package"]}
    expected = {}
    for pkg in notices.packages(windows, "kestrel-cli"):
        name, version, source = pkg["name"], pkg["version"], pkg["source"]
        checksum = checksums.get((name, version, source))
        require(checksum and source and source.startswith("registry+"),
                f"Missing locked registry provenance for {name}")
        expected[f"{name} {version}"] = checksum
    # verify_receipt already checked section structure, uniqueness and counts.
    recorded = {}
    for section in report.decode().split("\n" + "=" * 72 + "\n")[1:]:
        title, _, checksum, _ = section.split("\n", 3)
        recorded[title] = checksum.removeprefix("Cargo.lock checksum: ")
    require(recorded == expected, "CLI notice entries differ from locked normal/build graph")
    return len(expected)


def verify(path, expected=None, expected_receipt=None, receipt_path=None):
    path = Path(path)
    hashes = verify_receipt.verify(path, expected, expected_receipt, receipt_path)
    with path.open("rb") as stream:
        snapshot = stream.read(verify_dev.MAX_ARCHIVE + 1)
    require(sha256(snapshot).hexdigest() == hashes[0], "ZIP changed after verification")
    with ZipFile(BytesIO(snapshot)) as archive:
        require("NOTICES.txt" in archive.namelist(), "The audit requires archived CLI notices")
        guests = check_artifacts(archive.read("kestrel.exe"))
        lock = archive.read("Cargo.lock")
        report = archive.read("NOTICES.txt")
    with package_dev.local_reader(package_dev.ROOT / "Cargo.lock") as stream:
        require(stream.read(len(lock) + 1) == lock, "Checkout and archived lockfiles differ")
    count = check_dependencies(lock, report)
    with package_dev.local_reader(package_dev.ROOT / "Cargo.lock") as stream:
        require(stream.read(len(lock) + 1) == lock, "Checkout lockfile changed during audit")
    return hashes, guests, count


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("zip", type=Path)
    parser.add_argument("--receipt", help="Saved JSON receipt under out/ (default out/build-cli.json)")
    parser.add_argument("--sha256", help="Independently recorded ZIP SHA-256")
    parser.add_argument("--receipt-sha256", help="Independently recorded receipt SHA-256")
    args = parser.parse_args()
    try:
        hashes, guests, count = verify(args.zip, args.sha256, args.receipt_sha256, args.receipt)
    except (OSError, ValueError, KeyError, BadZipFile, EOFError, RecursionError,
            NotImplementedError, struct.error, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Guest audit failed: {error}\n")
    for label, digest in zip(("ZIP", "Receipt", "CLI", "Cargo.lock"), hashes, strict=True):
        print(f"{label} SHA-256 {digest}")
    for name, digest in guests.items():
        print(f"{name} SHA-256 {digest} (one exact match in archived kestrel.exe)")
    print(f"Matched {count} Windows normal/build notice checksums. Guests depend only on local SDK.")
    print("Unsigned consistency check only. Source, sysroot and license coverage remain unverified.")
