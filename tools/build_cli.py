"""Build the native Windows debug CLI and atomically record out/build-cli.json.

Run python -B tools/build_cli.py from the checkout. This receipt describes a
local Cargo invocation. Source identity and package checks are separate.
Use --receipt out/packages/build-01.json to preserve a new terminal receipt.
"""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

if __package__:
    from . import package_dev as package
else:
    import package_dev as package


HOST = "x86_64-pc-windows-msvc"
EXE = "target/debug/kestrel.exe"
RECIPE = [
    "cargo", "build", "--locked", "--offline", "--package", "kestrel-cli",
    "--bin", "kestrel", "--profile", "dev", "--target-dir", "target",
    "--message-format=json-render-diagnostics",
]
VERSION = r"\d+\.\d+\.\d+(?:-(?:nightly|beta)(?:\.\d+)?)?"
DATE = r"\d{4}-\d{2}-\d{2}"
BANNER = rf"{VERSION} \([0-9a-f]{{7,40}} {DATE}\)"
RUSTC = (
    rf"rustc {BANNER}\nbinary: rustc\ncommit-hash: [0-9a-f]{{40}}\n"
    rf"commit-date: {DATE}\nhost: {HOST}\nrelease: {VERSION}\nLLVM version: \d+\.\d+\.\d+\n?"
)


def receipt_path(request):
    """Validate receipt path syntax only. Callers must also check the filesystem."""
    out = package.ROOT / "out"
    raw = Path(request)
    if raw.anchor and not raw.is_absolute():
        raise ValueError("Use an absolute or checkout-relative receipt path")
    dest = package.ROOT / raw
    relative = dest.relative_to(out)
    if dest.suffix != ".json":
        raise ValueError("Use a JSON receipt under out/")
    for part in relative.parts:
        # Reject traversal, alternate streams, short names and Windows devices
        # before any component can be normalized by a filesystem operation.
        if (part in (".", "..") or part.endswith((" ", "."))
                or re.search(r'[\x00-\x1f<>:"/\\|?*~]', part)
                or re.fullmatch(r"CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:LPT|COM)[0-9¹²³]",
                                part.partition(".")[0].rstrip(), re.I)):
            raise ValueError("Invalid receipt path component")
    return dest


def new_receipt_path(request):
    """Validate a fresh path before invoking any build commands."""
    dest = receipt_path(request)
    if dest.relative_to(package.ROOT).as_posix().lower() == "out/build-cli.json":
        raise ValueError("Choose a separate archive name for the final receipt")
    folder = package.ROOT
    for part in dest.parent.relative_to(package.ROOT).parts:
        folder /= part
        try:
            package.local_stat(folder, directory=True)
        except FileNotFoundError:
            folder.mkdir()
            package.local_stat(folder, directory=True)
    try:
        dest.lstat()
    except FileNotFoundError:
        return dest
    raise FileExistsError("Receipt already exists. Choose a fresh name.")


def publish(receipt, archive=None):
    folder = archive.parent if archive is not None else package.ROOT / "out"
    if archive is None:
        folder.mkdir(exist_ok=True)
    package.local_stat(folder, directory=True)
    temp = tempfile.NamedTemporaryFile("w", dir=folder, encoding="utf-8", delete=False)
    path = Path(temp.name)
    try:
        with temp:
            json.dump(receipt, temp, indent=2, sort_keys=True)
            temp.write("\n")
            temp.flush()
            os.fsync(temp.fileno())
        package.local_stat(folder, directory=True)
        if archive is None:
            path.replace(folder / "build-cli.json")
        elif os.name == "nt":
            # Windows rename fails if a late writer has claimed the name.
            path.rename(archive)
        else:
            # POSIX rename would replace an existing destination.
            os.link(path, archive)
    finally:
        path.unlink(missing_ok=True)


def version(command, pattern, env):
    # Only recognized version fields enter the receipt. Preserve original newlines.
    data = subprocess.check_output(command, cwd=package.ROOT, env=env).decode("ascii")
    if not re.fullmatch(pattern, data.replace("\r\n", "\n")):
        raise ValueError("unrecognized toolchain")
    return data


def lock_digest():
    with package.local_reader(package.ROOT / "Cargo.lock") as stream:
        return package.digest(stream)


def confirmed_cli(output):
    # A successful exit alone could leave us hashing an old binary after
    # a target override. Require Cargo to identify the expected artifact.
    found = False
    for line in output.splitlines():
        msg = json.loads(line)
        if not isinstance(msg, dict):
            return False
        if msg.get("reason") == "compiler-artifact" and msg.get("executable"):
            target = msg.get("target")
            if (found or not isinstance(target, dict) or target.get("name") != "kestrel"
                    or target.get("kind") != ["bin"] or not isinstance(msg["executable"], str)
                    or Path(msg["executable"]) != package.ROOT / EXE):
                return False
            found = True
    return found


def build(receipt_path=None):
    archive = new_receipt_path(receipt_path) if receipt_path is not None else None
    receipt = {
        "format": 1, "status": "running", "target": HOST, "profile": "debug",
        "recipe": RECIPE, "exe": EXE,
    }
    publish(receipt)
    start = time.monotonic_ns()
    failure = "lock_unreadable"
    try:
        receipt["lock_sha256"] = lock_digest()
        # Use the same native compiler we query, with no toolchain wrappers.
        env = dict(os.environ, RUSTC="rustc", RUSTC_WRAPPER="", RUSTC_WORKSPACE_WRAPPER="")
        env.pop("CARGO_BUILD_TARGET", None)
        failure = "rustc_host_or_version"
        receipt["rustc_vv"] = version(["rustc", "-Vv"], RUSTC, env)
        failure = "cargo_version"
        receipt["cargo_version"] = version(["cargo", "--version"], rf"cargo {BANNER}\n?", env)
        failure = "cargo_build"
        result = subprocess.run(RECIPE, cwd=package.ROOT, env=env, stdout=subprocess.PIPE)
        receipt["cargo_exit"] = result.returncode
        failure = "lock_changed"
        receipt["lock_after_sha256"] = lock_digest()
        if receipt["lock_after_sha256"] != receipt["lock_sha256"]:
            raise ValueError
        failure = "cargo_build"
        result.check_returncode()
        failure = "cli_artifact"
        if not confirmed_cli(result.stdout):
            raise ValueError
        with package.local_reader(package.ROOT / EXE) as stream:
            before = os.fstat(stream.fileno())
            digest = package.digest(stream)
            after = package.local_stat(package.ROOT / EXE)
            if (not before.st_size or stream.tell() != before.st_size
                    or not os.path.samestat(before, after) or before.st_size != after.st_size
                    or before.st_mtime_ns != after.st_mtime_ns):
                raise ValueError
        receipt.update(status="passed", exe_sha256=digest, exe_bytes=before.st_size)
    except (OSError, ValueError, subprocess.CalledProcessError):
        receipt.update(status="failed", failure=failure)
    receipt["elapsed_ms"] = (time.monotonic_ns() - start) // 1_000_000
    publish(receipt)
    if archive is not None:
        publish(receipt, archive)
    return receipt


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--receipt", type=Path, metavar="PATH",
                        help="Also save the final result to a new JSON file under out/")
    args = parser.parse_args()
    try:
        report = build(args.receipt)
    except FileExistsError:
        sys.exit("Receipt destination already exists. Choose a fresh name.")
    except (OSError, ValueError):
        sys.exit("Unable to publish the build receipt. Disregard any prior receipt.")
    if args.receipt is not None:
        print(f"Preserved receipt {args.receipt}")
    if report["status"] != "passed":
        sys.exit(f"CLI build failed ({report['failure']}). See out/build-cli.json.")
    print(f"{EXE}  SHA-256 {report['exe_sha256']}  out/build-cli.json")
