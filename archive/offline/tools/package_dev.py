"""Stage an existing Kestrel CLI as an unsigned Windows ZIP for local testing.

Example: python tools/package_dev.py --profile debug --notices out/notices.txt
This records the checkout at packaging time. It cannot attest which sources
produced an existing binary or establish readiness for redistribution.
"""

import argparse
from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile
from zipfile import ZIP_STORED, ZipFile, ZipInfo

if __package__:
    from .verify_dev import LIMITS, MAX_ARCHIVE, MIB, check_notices
else:
    from verify_dev import LIMITS, MAX_ARCHIVE, MIB, check_notices


ROOT = Path(__file__).resolve().parents[1]
SCOPE = ("--", ".", ":(exclude)out/**", ":(exclude)target/**")
TEXTS = (
    "Cargo.lock", "README.md", "LICENSE",
    "LICENSES/Apache-2.0.txt", "LICENSES/CC-BY-SA-4.0.txt",
    "LICENSES/GPL-3.0-only.txt", "LICENSES/MIT.txt",
)
NOTICES = "out/notices.txt"


def git(*args):
    return subprocess.check_output(["git", "--no-optional-locks", *args], cwd=ROOT)


def local_stat(path, *, directory=False):
    """Validate each component before descending, including Windows junctions."""
    parts = path.relative_to(ROOT).parts
    if not parts or ".." in parts:
        raise ValueError(f"Invalid checkout path: {path}")
    current = ROOT
    for index, part in enumerate(parts):
        current /= part
        info = current.lstat()
        if stat.S_ISLNK(info.st_mode) or (
            getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        ):
            raise ValueError(f"Redirected checkout path: {current}")
        expected = stat.S_ISDIR if directory or index < len(parts) - 1 else stat.S_ISREG
        if not expected(info.st_mode):
            raise ValueError(f"Unexpected file type: {current}")
    return info


@contextmanager
def local_reader(path):
    expected = local_stat(path)
    with path.open("rb") as stream:
        if not os.path.samestat(expected, os.fstat(stream.fileno())):
            raise ValueError(f"Input changed while opening: {path}")
        yield stream


def digest(stream, destination=None):
    result = sha256()
    for chunk in iter(lambda: stream.read(1024 * 1024), b""):
        result.update(chunk)
        if destination is not None:
            destination.write(chunk)
    return result.hexdigest()


def checkout():
    revision = git("rev-parse", "--verify", "HEAD").decode("ascii").strip()
    dirty = bool(git("status", "--porcelain=v1", "-z", "--untracked-files=all", *SCOPE))
    names = git("ls-files", "-z", "--cached", "--others", "--exclude-standard", *SCOPE)
    tree = sha256()
    # Hash actual worktree bytes, including untracked source and staged changes.
    # Deleted files are absent. Paths are sorted UTF-8 with slash separators.
    for name in sorted(set(names.split(b"\0")) - {b""}):
        path = ROOT / name.decode("utf-8")
        try:
            with local_reader(path) as stream:
                checksum = digest(stream)
        except FileNotFoundError:
            continue
        tree.update(name + b"\0" + bytes.fromhex(checksum))
    return {"revision": revision, "dirty": dirty, "source_sha256": tree.hexdigest()}


def payload(profile, notices):
    if profile not in ("debug", "release") or notices not in (None, NOTICES):
        raise ValueError("Unsupported package input")
    # Never discover payloads from a directory, Git, source tree or replay output.
    items = {name: ROOT / name for name in TEXTS}
    items["kestrel.exe"] = ROOT / "target" / profile / "kestrel.exe"
    if notices is not None:
        items["NOTICES.txt"] = ROOT / NOTICES
    return items


def entry(name):
    # Stable bytes across time zones, host file modes and zlib versions.
    info = ZipInfo(name, (1980, 1, 1, 0, 0, 0))
    info.create_system = 3
    info.external_attr = (stat.S_IFREG | (0o755 if name == "kestrel.exe" else 0o644)) << 16
    info.compress_type = ZIP_STORED
    return info


def write_archive(stream, profile, notices, source):
    items = payload(profile, notices)
    files = {}
    with ZipFile(stream, "w") as archive:
        for name, path in sorted(items.items()):
            with local_reader(path) as src, archive.open(entry(name), "w") as dst:
                info = os.fstat(src.fileno())
                if name == "kestrel.exe":
                    # Cargo may hard-link the CLI to deps. Never accept an alias of replay.
                    try:
                        replay = local_stat(path.with_name("kestrel-replay.exe"))
                    except FileNotFoundError:
                        pass
                    else:
                        if os.path.samestat(info, replay):
                            raise ValueError("Refusing replay executable")
                elif info.st_nlink != 1:
                    raise ValueError(f"Linked package text: {path}")
                if info.st_size > LIMITS.get(name, 2 * MIB):
                    raise ValueError(f"Package input exceeds verification limit: {name}")
                checksum = digest(src, dst)
                if not info.st_size or src.tell() != info.st_size:
                    raise ValueError(f"Empty or changed package input: {path}")
                files[name] = {"sha256": checksum, "bytes": src.tell()}
        manifest = {
            "format": 1,
            "purpose": "Unsigned Windows CLI for local development only. Do not distribute.",
            "profile": profile,
            "checkout_at_packaging": source,
            "external_notices_included": "NOTICES.txt" in items,
            "files": files,
        }
        data = (json.dumps(manifest, sort_keys=True, indent=2) + "\n").encode("utf-8")
        if len(data) > LIMITS["manifest.json"]:
            raise ValueError("Manifest exceeds verification limit")
        archive.writestr(entry("manifest.json"), data)

    if stream.seek(0, os.SEEK_END) > MAX_ARCHIVE:
        raise ValueError("Archive exceeds verification limit")
    with ZipFile(stream) as archive:
        if archive.namelist() != [*files, "manifest.json"] or archive.read("manifest.json") != data:
            raise ValueError("Archive index or manifest mismatch")
        for name, metadata in files.items():
            with archive.open(name) as src:
                if digest(src) != metadata["sha256"] or src.tell() != metadata["bytes"]:
                    raise ValueError(f"Archive verification failed for {name}")
        # Check the exact bytes going into the ZIP, even if the generator
        # replaces out/notices.txt while the package is being assembled.
        if notices is not None:
            with archive.open("NOTICES.txt") as report:
                return check_notices(report, files["Cargo.lock"]["sha256"])
    return None


def stage(profile, notices):
    source = checkout()
    output = ROOT / "out" / "packages"
    for folder in (output.parent, output):
        try:
            local_stat(folder, directory=True)
        except FileNotFoundError:
            folder.mkdir()
            local_stat(folder, directory=True)
    with tempfile.TemporaryDirectory(dir=output) as staging:
        temporary = Path(staging) / "local.zip"
        local_stat(temporary.parent, directory=True)
        with temporary.open("x+b") as stream:
            counts = write_archive(stream, profile, notices, source)
            stream.seek(0)
            checksum = digest(stream)
        if source != checkout():
            raise ValueError("Checkout changed during packaging. Retry with stable inputs.")
        final = output / f"kestrel-local-windows-{profile}-{checksum[:16]}.zip"
        local_stat(output, directory=True)
        try:
            local_stat(final)
        except FileNotFoundError:
            temporary.rename(final)
        else:
            with local_reader(final) as previous:
                if digest(previous) != checksum:
                    raise ValueError(f"Refusing to overwrite a different file: {final}")
    print(f"Local development only, unsigned\nZIP {final}\nSHA-256 {checksum}")
    print(f"Revision {source['revision']}  dirty={source['dirty']}\nSource SHA-256 {source['source_sha256']}")
    if counts is None:
        print("External notices omitted")
    else:
        total, flagged = counts
        print(f"Windows CLI notices flagged {flagged} of {total} dependencies for manual review.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profile", choices=["debug", "release"], default="debug")
    parser.add_argument("--notices", choices=[NOTICES], help="Include matching Windows CLI notices")
    args = parser.parse_args()
    try:
        stage(args.profile, args.notices)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Packaging failed: {error}\n")
