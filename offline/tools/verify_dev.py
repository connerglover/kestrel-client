"""Verify a local Kestrel development ZIP without extracting or running it.

An unsigned manifest checks consistency. Use --sha256 with a separately
trusted digest to compare the complete archive against a known build.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import struct
from zipfile import BadZipFile, ZIP_STORED, ZipFile

if __package__:
    from . import notice_sources
    from .notices import PARSER_ARCHIVE, PARSER_HEADERS, UPSTREAM_INCLUDED, UPSTREAM_MISSING
else:
    import notice_sources
    from notices import PARSER_ARCHIVE, PARSER_HEADERS, UPSTREAM_INCLUDED, UPSTREAM_MISSING


# Independent allowlist for package_dev.py format 1. No replay or game inputs.
REQUIRED = {
    "kestrel.exe", "Cargo.lock", "README.md", "LICENSE",
    "LICENSES/Apache-2.0.txt", "LICENSES/CC-BY-SA-4.0.txt",
    "LICENSES/GPL-3.0-only.txt", "LICENSES/MIT.txt",
}
PURPOSE = "Unsigned Windows CLI for local development only. Do not distribute."
MIB = 1024 * 1024
MAX_ARCHIVE = 160 * MIB
LIMITS = {"manifest.json": 16 * 1024, "kestrel.exe": 128 * MIB, "NOTICES.txt": 16 * MIB}
END = struct.Struct("<4s4H2IH")
SHA = re.compile("[0-9a-f]{64}")
NOTICE_HEADER = re.compile(
    rb"Kestrel third-party notices\n"
    rb"Target: x86_64-pc-windows-msvc \(kestrel-cli, default features, normal and build dependencies\)\n"
    rb"Cargo\.lock SHA-256: ([0-9a-f]{64})\n"
    rb"External packages: (?P<total>0|[1-9][0-9]*)\n"
    rb"Scope: crate root notices, notice directories and declared license files\."
    rb"(?P<headers> Includes pinned wasmparser source headers\.)?"
    rb"(?P<upstream> Includes pinned upstream license texts\."
    rb" Review flags assess packaged documents first\.)?\n"
    rb"Review vendored material, assets, native components and the final distribution separately\.\n"
    rb"Packages requiring review: (?P<flagged>0|[1-9][0-9]*)\n"
)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def unique_object(pairs):
    obj = dict(pairs)
    require(len(obj) == len(pairs), "Duplicate JSON key")
    return obj


def check_manifest(data, names):
    doc = json.loads(data.decode("utf-8"), object_pairs_hook=unique_object)
    fields = {"format", "profile", "purpose", "checkout_at_packaging",
              "external_notices_included", "files"}
    require(isinstance(doc, dict) and set(doc) == fields, "Unexpected manifest fields")
    require(type(doc["format"]) is int and doc["format"] == 1 and doc["purpose"] == PURPOSE,
            "Unsupported package format or purpose")
    require(doc["profile"] in ("debug", "release"), "Unsupported build profile")
    require(doc["external_notices_included"] is ("NOTICES.txt" in names), "Inconsistent notices")
    source = doc["checkout_at_packaging"]
    require(isinstance(source, dict) and set(source) == {"dirty", "revision", "source_sha256"},
            "Invalid checkout metadata")
    require(type(source["dirty"]) is bool and isinstance(source["revision"], str)
            and re.fullmatch("[0-9a-f]{40}|[0-9a-f]{64}", source["revision"])
            and isinstance(source["source_sha256"], str) and SHA.fullmatch(source["source_sha256"]),
            "Invalid revision or source hash")
    files = doc["files"]
    require(isinstance(files, dict) and set(files) == names, "Manifest payload list mismatch")
    for record in files.values():
        require(isinstance(record, dict) and set(record) == {"sha256", "bytes"}
                and type(record["bytes"]) is int and isinstance(record["sha256"], str)
                and SHA.fullmatch(record["sha256"]), "Invalid manifest file record")
    return doc


def check_directory(stream):
    # Bound the central directory before ZipFile allocates entries. The local
    # writer emits one disk, no ZIP64 structures, no comments and no preamble.
    size = stream.seek(0, os.SEEK_END)
    require(END.size + 20 <= size <= MAX_ARCHIVE, "Invalid ZIP length")
    stream.seek(-END.size, os.SEEK_END)
    magic, disk, start, count, total, length, offset, comment = END.unpack(stream.read(END.size))
    require(magic == b"PK\x05\x06" and disk == start == comment == 0 and count == total
            and total in (len(REQUIRED) + 1, len(REQUIRED) + 2)
            and 0 < length <= 4096 and offset + length == size - END.size,
            "Invalid ZIP directory or unsupported entry count")
    stream.seek(-END.size - 20, os.SEEK_END)
    require(stream.read(4) != b"PK\x06\x07", "Unsupported ZIP64 locator")
    return total, offset


def check_entries(stream, archive, total, offset):
    infos = archive.infolist()
    names = REQUIRED | ({"NOTICES.txt"} if total == len(REQUIRED) + 2 else set())
    expected = sorted(names) + ["manifest.json"]
    require([item.orig_filename for item in infos] == expected,
            "Unexpected, missing, duplicated or aliased entry")
    position = 0
    for item, name in zip(infos, expected, strict=True):
        mode = stat.S_IFREG | (0o755 if name == "kestrel.exe" else 0o644)
        require(item.filename == name and item.create_system == 3 and item.external_attr == mode << 16
                and item.compress_type == ZIP_STORED and item.flag_bits == 0
                and not item.comment and not item.extra and item.volume == 0,
                f"Unsupported file type or metadata for {name}")
        require(0 < item.file_size == item.compress_size <= LIMITS.get(name, 2 * MIB),
                f"Invalid size for {name}")
        # Compare the entire local header, including the raw file name. A second
        # name, extra field, shared data offset or unlisted local record fails.
        require(item.header_offset == position, "Non-contiguous local files")
        stream.seek(position)
        header = item.FileHeader()
        require(stream.read(len(header)) == header, f"Local header mismatch for {name}")
        position += len(header) + item.file_size
    require(position == offset, "Unexpected data before directory")
    return names


def check_documents(title, checksum, reason, documents, upstream_report):
    """Validate pinned texts from the report without reading local license files."""
    parts = re.split(r"\n--- ([^\n]+) ---\n", documents)
    require(not parts[0] and all(d.endswith("\n") and d.strip() for d in parts[2::2]),
            "Missing or malformed notice document")
    flags = set(reason.split(", "))
    missing = "no notice files" in flags
    if not documents:
        require(missing or reason == "non-registry dependency or missing checksum",
                "Missing notice documents without review")
    labels = parts[1::2]
    has_headers = any(label.endswith(" (source header only)") for label in labels)
    has_upstream = any(label.startswith("Upstream license: ") for label in labels)
    require(has_headers == ("source headers included for attribution only" in flags),
            "Source attribution review mismatch")
    require(has_upstream == (UPSTREAM_INCLUDED in flags)
            and (not has_upstream or upstream_report), "Upstream license review mismatch")
    # Legacy reports lack both the scope marker and the supplemental review.
    if upstream_report or UPSTREAM_MISSING in flags:
        require((UPSTREAM_MISSING in flags) == (missing and not has_upstream),
                "Missing upstream license review mismatch")
    expected = {}
    parser = title == "wasmparser 0.228.0" and checksum == PARSER_ARCHIVE
    if has_headers:
        require(parser and missing, "Unexpected source attribution")
        expected.update({f"{key} (source header only)": sha for key, sha in PARSER_HEADERS.items()})
    if has_upstream or (upstream_report and missing):
        pin = notice_sources.PINNED.get((*title.split(), checksum))
        require(missing and has_upstream == (pin is not None), "Unexpected or missing upstream license")
        if pin:
            require(not parser or has_headers, "Missing wasmparser attribution")
            expected[pin.label] = pin.sha256
    if expected:
        # Each rendered document gets one framing LF, in addition to any LF
        # belonging to the original. Reject added, repeated or altered blocks.
        actual = {key: hashlib.sha256(value.removesuffix("\n").encode()).hexdigest()
                  for key, value in zip(labels, parts[2::2], strict=True)}
        require(len(labels) == len(expected) and actual == expected,
                "Unrecognized or missing pinned notice document")
    elif missing:
        require(not labels, "Unexpected replacement for missing notice files")
    return has_headers, has_upstream


def check_notices(stream, lock_digest):
    """Check the draft's structure and lock binding, without certifying terms."""
    lines = [stream.readline(513) for _ in range(7)]
    require(all(line.endswith(b"\n") and len(line) <= 512 for line in lines),
            "Truncated or oversized notices header")
    header = NOTICE_HEADER.fullmatch(b"".join(lines))
    require(header, "Expected Windows kestrel-cli notices header")
    require(header[1].decode("ascii") == lock_digest, "Stale notices differ from archived Cargo.lock")
    total, flagged = int(header["total"]), int(header["flagged"])
    require(0 <= flagged <= total and total > 0, "Invalid notice package or review count")
    body = stream.read(LIMITS["NOTICES.txt"] + 1)
    require(len(body) + sum(map(len, lines)) <= LIMITS["NOTICES.txt"], "Oversized notices")
    text = body.decode("utf-8")
    require(text.endswith("\n") and not any(c in text for c in ("\0", "\r", "\ufeff")),
            "Invalid notice text")
    # notices.py emits one review per flagged package, then one section per
    # package. Missing documents are permitted only when explicitly reported.
    separator = "\n" + "=" * 72 + "\n"
    require(text.count(separator) == total, "Notice package count differs from body")
    review_text, *sections = text.split(separator)
    require(review_text.count("\n") == flagged and (not review_text or review_text.endswith("\n")),
            "Notice review count differs from body")
    reviews = {}
    for line in review_text.splitlines():
        title, _, reason = line.partition(" — ")
        require(reason.strip() and title not in reviews, "Invalid or duplicate notice review")
        reviews[title] = reason
    require(len(reviews) == flagged, "Invalid notice review lines")
    titles = set()
    has_headers = False
    has_upstream = False
    for section in sections:
        fields = section.split("\n", 3)
        require(len(fields) == 4, "Incomplete notice section")
        title, license_line, checksum, documents = fields
        require(re.fullmatch(r"[A-Za-z0-9_-]+ [0-9][A-Za-z0-9.+-]*", title)
                and title not in titles, "Invalid or duplicate notice package")
        titles.add(title)
        require(re.fullmatch(r"Declared license: \S.*", license_line)
                and re.fullmatch(r"Cargo\.lock checksum: (?:[a-f0-9]{64}|unavailable)", checksum),
                "Invalid notice license or checksum")
        excerpts, upstream = check_documents(
            title, checksum.removeprefix("Cargo.lock checksum: "), reviews.get(title, ""),
            documents, bool(header["upstream"]),
        )
        has_headers |= excerpts
        has_upstream |= upstream
    require(reviews.keys() <= titles, "Unknown package in notice reviews")
    require(bool(header["headers"]) == has_headers, "Source attribution scope mismatch")
    require(bool(header["upstream"]) == has_upstream, "Upstream license scope mismatch")
    return total, flagged


def verify_stream(stream):
    total, offset = check_directory(stream)
    with ZipFile(stream) as archive:
        names = check_entries(stream, archive, total, offset)
        doc = check_manifest(archive.read("manifest.json"), names)
        for name, record in doc["files"].items():
            require(record["bytes"] == archive.getinfo(name).file_size, f"Length mismatch for {name}")
            with archive.open(name) as payload:
                digest = hashlib.file_digest(payload, "sha256").hexdigest()
            require(digest == record["sha256"], f"SHA-256 mismatch for {name}")
        if "NOTICES.txt" in names:
            with archive.open("NOTICES.txt") as report:
                check_notices(report, doc["files"]["Cargo.lock"]["sha256"])
    stream.seek(0)
    return doc, hashlib.file_digest(stream, "sha256").hexdigest()


def verify(path, expected=None):
    path = Path(path).absolute()
    require(path.suffix.lower() == ".zip" and ".." not in path.parts, "Expected a local ZIP path")
    if os.name == "nt":
        require(re.fullmatch("[A-Za-z]:", path.drive) and all(":" not in p for p in path.parts[1:]),
                "Expected a local drive path")
    for part in [*reversed(path.parents), path]:
        info = part.lstat()
        require(not stat.S_ISLNK(info.st_mode)
                and not getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT,
                "Redirected ZIP path")
    require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, "Expected a regular file with one link")
    with path.open("rb") as stream:
        require(os.path.samestat(info, os.fstat(stream.fileno())), "ZIP changed while opening")
        doc, digest = verify_stream(stream)
        after = os.fstat(stream.fileno())
        require((info.st_size, info.st_mtime_ns) == (after.st_size, after.st_mtime_ns),
                "ZIP changed while reading")
    if expected is not None:
        require(expected.lower() == digest, "Expected ZIP SHA-256 differs")
    if path.name.casefold().startswith("kestrel-local-windows-"):
        require(path.name == f"kestrel-local-windows-{doc['profile']}-{digest[:16]}.zip",
                "Package name does not match profile and digest")
    return doc, digest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("zip", type=Path)
    parser.add_argument("--sha256", help="Separately trusted SHA-256 of the entire ZIP")
    args = parser.parse_args()
    try:
        manifest, checksum = verify(args.zip, args.sha256)
    except (OSError, ValueError, BadZipFile, EOFError, RecursionError,
            NotImplementedError, struct.error) as error:
        parser.exit(1, f"Verification failed: {error}\n")
    print(f"Verified {len(manifest['files'])} payloads and manifest, unsigned {manifest['profile']} build")
    print(f"ZIP SHA-256 {checksum}\nCLI SHA-256 {manifest['files']['kestrel.exe']['sha256']}")
