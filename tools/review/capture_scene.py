"""Refresh the local 3D gallery from Kestrel's offscreen Rust renderer."""
import hashlib
import json
import os
from datetime import datetime, timezone
from pathlib import Path
import re
import stat
import subprocess
import tempfile
import uuid


ROOT = Path(__file__).absolute().parents[2]
INPUTS = ("Cargo.toml", "Cargo.lock", ".cargo", "crates", "archive/apps/studio")
FRAME_IDS = ("overview", "detail", "wide")
COUNTERS = ("draws", "triangles", "culled", "resident_bytes")
PNG_LIMIT = 8 * 1024 * 1024


def local_entry(path, *, directory=False):
    """Check directory components and reject symlinks and Windows junctions."""
    for parent in reversed(path.parents):
        info = parent.lstat()
        if not stat.S_ISDIR(info.st_mode) or redirected(info):
            raise ValueError("Expected a local directory")
    info = path.lstat()
    valid_type = stat.S_ISDIR if directory else stat.S_ISREG
    if redirected(info) or not valid_type(info.st_mode):
        raise ValueError("Expected a local directory" if directory else "Expected a regular file")
    return info


def redirected(info):
    return (stat.S_ISLNK(info.st_mode)
            or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)


def make_directory(path):
    local_entry(path.parent, directory=True)
    path.mkdir(exist_ok=True)
    local_entry(path, directory=True)


def read_local(path, limit):
    info = local_entry(path)
    if info.st_nlink != 1 or info.st_size > limit:
        raise ValueError("Linked or oversized gallery file")
    with path.open("rb") as file:
        opened = os.fstat(file.fileno())
        # Windows handles and paths can disagree on ctime and last access.
        # Compare stable identity and content metadata across the two APIs.
        if (not os.path.samestat(opened, info) or opened.st_nlink != 1
                or opened.st_size != info.st_size or opened.st_mtime_ns != info.st_mtime_ns):
            raise ValueError("Gallery file changed while opening")
        data = file.read(limit + 1)
        final = local_entry(path)
        if (len(data) != info.st_size or not os.path.samestat(final, info)
                or final.st_nlink != 1 or final.st_size != info.st_size
                or final.st_mtime_ns != info.st_mtime_ns or final.st_ctime_ns != info.st_ctime_ns):
            raise ValueError("Gallery file changed while reading")
    return data


def invoke(root, command, label, *, timeout=30, env=None):
    # Keep raw paths and diagnostics out of the gallery and console.
    result = subprocess.run(command, cwd=root, capture_output=True, timeout=timeout, env=env)
    if result.returncode:
        raise ValueError(f"{label} failed (exit {result.returncode})")
    return result


def revision(root):
    changed = invoke(root, [
        "git", "status", "--porcelain=v1", "--untracked-files=all", "--ignored",
        "--", *INPUTS,
    ], "Renderer source status").stdout
    if changed:
        raise ValueError("Commit the renderer and gallery inputs before capturing")
    tracked = invoke(root, ["git", "ls-files", "-z", "--", *INPUTS], "Renderer input list")
    for name in tracked.stdout.split(b"\0")[:-1]:
        local_entry(root / os.fsdecode(name))
    result = invoke(root, ["git", "log", "-1", "--format=%H", "--", *INPUTS],
                    "Renderer revision")
    commit = result.stdout.decode("ascii").strip()
    if not re.fullmatch(r"[a-f0-9]{7,40}", commit):
        raise ValueError("Missing renderer revision")
    return commit


def captures(run):
    summary = json.loads(read_local(run / "summary.json", 16 * 1024))
    frames = summary.get("frames") if isinstance(summary, dict) else None
    if (not isinstance(frames, list) or len(frames) != len(FRAME_IDS)
            or any(not isinstance(frame, dict) or frame.get("id") not in FRAME_IDS
                   for frame in frames)):
        raise ValueError("Invalid gallery frame list")
    by_id = {frame["id"]: frame for frame in frames}
    if len(by_id) != len(FRAME_IDS):
        raise ValueError("Duplicate gallery frame")

    for name in FRAME_IDS:
        frame = by_id[name]
        stats = {field: frame.get(field) for field in COUNTERS}
        if any(type(value) is not int or not 0 <= value < 2**53 for value in stats.values()):
            raise ValueError("Invalid gallery counters")
        png = read_local(run / f"{name}.png", PNG_LIMIT)
        if not png.startswith(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"):
            raise ValueError("Gallery frame is missing its PNG header")
        yield dict(id=name, **stats, sha256=hashlib.sha256(png).hexdigest()), png


def atomic_write(path, data, *, replace=False):
    local_entry(path.parent, directory=True)
    try:
        local_entry(path)
        if not replace:
            if read_local(path, PNG_LIMIT) != data:
                raise ValueError("Existing gallery image differs from its content hash")
            return
    except FileNotFoundError:
        pass

    file = tempfile.NamedTemporaryFile(dir=path.parent, prefix=".capture-", delete=False)
    temp = Path(file.name)
    try:
        with file:
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
        local_entry(path.parent, directory=True)
        if replace:
            os.replace(temp, path)
        else:
            try:
                os.link(temp, path)
            except FileExistsError:
                if read_local(path, PNG_LIMIT) != data:
                    raise ValueError("Existing gallery image differs from its content hash")
    finally:
        local_entry(temp.parent, directory=True)
        temp.unlink(missing_ok=True)


def refresh(root):
    commit = revision(root)
    output = root / "out"
    gallery = output / "gallery"
    target = root / "target"
    for folder in (target, output, gallery):
        make_directory(folder)
    binary = target / "debug" / "examples" / ("gallery.exe" if os.name == "nt" else "gallery")
    for folder in (target / "debug", binary.parent):
        if os.path.lexists(folder):
            local_entry(folder, directory=True)
    if os.path.lexists(binary):
        local_entry(binary)

    # Use Cargo's reported output to avoid accidentally running a stale executable
    # if a local configuration changes the build target.
    build = invoke(root, [
        "cargo", "build", "--offline", "--locked", "-p", "kestrel-studio", "--example",
        "gallery", "--message-format=json",
    ], "Offline gallery build", timeout=600, env={**os.environ, "CARGO_TARGET_DIR": str(target)})
    artifacts = (json.loads(line) for line in build.stdout.splitlines())
    if not any(
        artifact.get("reason") == "compiler-artifact"
        and artifact.get("target", {}).get("name") == "gallery"
        and artifact.get("executable") and Path(artifact["executable"]) == binary
        for artifact in artifacts
    ):
        raise ValueError("Cargo did not report the expected gallery executable")
    local_entry(binary)
    run = output / f"gallery-{uuid.uuid4().hex}"
    if os.path.lexists(run):
        raise ValueError("Gallery run path already exists")
    result = invoke(root, [binary, run], "Offscreen render", timeout=120)
    text = result.stderr.decode("utf-8", errors="replace")
    adapters = [line.removeprefix("GPU: ") for line in text.splitlines() if line.startswith("GPU: ")]
    if len(adapters) != 1 or not re.fullmatch(
        r"[A-Za-z0-9][A-Za-z0-9 ._+(),@&-]{0,99} \([A-Za-z0-9-]{1,16}\)", adapters[0]
    ):
        raise ValueError("Missing or invalid GPU adapter name")

    timestamp = datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")
    local_entry(run, directory=True)
    frames = list(captures(run))
    if revision(root) != commit:
        raise ValueError("Renderer revision changed during capture")

    for frame, png in frames:
        atomic_write(gallery / f"{frame['sha256']}.png", png)
    manifest = dict(revision=commit, captured=timestamp, adapter=adapters[0],
                    frames=[frame for frame, _ in frames])
    atomic_write(gallery / "current.json", (json.dumps(manifest) + "\n").encode(), replace=True)


if __name__ == "__main__":
    try:
        refresh(ROOT)
    except subprocess.TimeoutExpired:
        raise SystemExit("Gallery capture timed out") from None
    except OSError:
        raise SystemExit("Gallery capture could not access a required local file") from None
    except ValueError as error:
        raise SystemExit(f"Gallery capture failed: {error}") from None
    print("Refreshed out/gallery/current.json")
