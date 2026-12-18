"""Compare a verified local ZIP with a build receipt without running a build.

Matching unsigned records show consistency only. They cannot prove source
identity, trust in the compiler or that the recorded command actually ran.
"""

import argparse
from hashlib import sha256
import json
import os
import re
import struct
from zipfile import BadZipFile

if __package__:
    from . import build_cli, package_dev, verify_dev
else:
    import build_cli
    import package_dev
    import verify_dev


MAX_RECEIPT = 16 * 1024
FIELDS = {
    "format", "status", "target", "profile", "recipe", "exe", "rustc_vv",
    "cargo_version", "lock_sha256", "lock_after_sha256", "cargo_exit",
    "exe_sha256", "exe_bytes", "elapsed_ms",
}
require = verify_dev.require


def read_receipt(path=None):
    path = package_dev.ROOT / "out/build-cli.json" if path is None else build_cli.receipt_path(path)
    with package_dev.local_reader(path) as stream:
        info = os.fstat(stream.fileno())
        require(info.st_nlink == 1 and 0 < info.st_size <= MAX_RECEIPT,
                "Expected a single regular receipt of at most 16 KiB")
        raw = stream.read(MAX_RECEIPT + 1)
        after = package_dev.local_stat(path)
        require(os.path.samestat(info, after) and len(raw) == info.st_size == after.st_size
                and info.st_mtime_ns == after.st_mtime_ns, "Receipt changed while reading")
    receipt = json.loads(raw.decode("utf-8"), object_pairs_hook=verify_dev.unique_object)
    require(isinstance(receipt, dict) and receipt.get("status") == "passed",
            "Expected a completed, successful build-cli receipt")
    require(set(receipt) == FIELDS and type(receipt["format"]) is int and receipt["format"] == 1,
            "Unexpected build receipt schema")
    require(receipt["target"] == build_cli.HOST and receipt["profile"] == "debug"
            and receipt["exe"] == build_cli.EXE and receipt["recipe"] == build_cli.RECIPE,
            "Unexpected CLI target, profile, executable or recipe")
    require(type(receipt["cargo_exit"]) is int and receipt["cargo_exit"] == 0
            and type(receipt["elapsed_ms"]) is int and receipt["elapsed_ms"] >= 0,
            "Invalid Cargo result")
    for name, pattern in (("rustc_vv", build_cli.RUSTC), ("cargo_version", rf"cargo {build_cli.BANNER}\n?")):
        banner = receipt[name]
        require(isinstance(banner, str) and banner.isascii()
                and re.fullmatch(pattern, banner.replace("\r\n", "\n")),
                f"Invalid {name} in receipt")
    return receipt, sha256(raw).hexdigest()


def verify(path, expected=None, expected_receipt=None, receipt_path=None):
    receipt, receipt_hash = read_receipt(receipt_path)
    if expected_receipt is not None:
        require(expected_receipt.lower() == receipt_hash, "Expected receipt SHA-256 differs")
    manifest, zip_hash = verify_dev.verify(path, expected)
    require(manifest["profile"] == receipt["profile"], "ZIP and receipt profiles differ")
    exe = manifest["files"]["kestrel.exe"]
    lock_hash = manifest["files"]["Cargo.lock"]["sha256"]
    require(receipt["lock_sha256"] == receipt["lock_after_sha256"] == lock_hash,
            "Archived Cargo.lock differs from the pre-build or post-build hash")
    require(type(receipt["exe_bytes"]) is int and receipt["exe_bytes"] == exe["bytes"]
            and receipt["exe_sha256"] == exe["sha256"],
            "Archived kestrel.exe differs from the recorded executable")
    return zip_hash, receipt_hash, exe["sha256"], lock_hash


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("zip")
    parser.add_argument("--sha256", help="Separately trusted ZIP SHA-256")
    parser.add_argument("--receipt", metavar="PATH",
                        help="JSON receipt under the checkout's out/ directory (default out/build-cli.json)")
    parser.add_argument("--receipt-sha256", help="Separately trusted SHA-256 of the selected receipt")
    args = parser.parse_args()
    try:
        hashes = verify(args.zip, args.sha256, args.receipt_sha256, args.receipt)
    except (OSError, ValueError, BadZipFile, EOFError, RecursionError,
            NotImplementedError, struct.error) as error:
        parser.exit(1, f"Receipt verification failed: {error}\n")
    print("The Windows debug CLI and lockfile match the unsigned build receipt.")
    for label, digest in zip(("ZIP", "Receipt", "CLI", "Cargo.lock"), hashes, strict=True):
        print(f"{label} SHA-256 {digest}")
