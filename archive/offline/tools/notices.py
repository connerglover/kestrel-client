"""Collect Windows dependency notices offline. Run with Python 3.12+.

Use --package kestrel-cli for the Windows CLI. Without it, cover the workspace.
Both modes write out/notices.txt for the local packaging tool.
Exit 0 means no automated flags, 1 requests review, 2 means generation failed.
An earlier report is stale on failure. Review bundled assets and native code separately.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import tomllib

if __package__:
    from . import notice_sources
else:
    import notice_sources


ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"
OUTPUT = ROOT / "out" / "notices.txt"
NOTICE = re.compile(
    r"^(?:licen[cs]es?|copying|copyrights?|notices?|authors|attribution|third[-_]party)(?:[._ -]|$)",
    re.I,
)
COPYRIGHT = re.compile(r"^\s*(?:copyright\s+(?:\(c\)\s+\w|\d{4})|(?:copyright\s+)?©\s*\d{4})", re.I | re.M)

# Each of these five headers appears verbatim in the locked archive. Preserve
# one representative of each distinct header across the 23 attributed files.
PARSER_ARCHIVE = "4abf1132c1fdf747d56bbc1bb52152400c70f336870f968b85e89ea422198ae3"
PARSER_HEADER_BYTES = 598  # Each reviewed block from /* through */, excluding the newline.
PARSER_HEADERS = {
    "src/lib.rs": "ebf9749659365b754245700441674991f3fa3af70c070f11f0433a81ef3b3e87",
    "src/validator.rs": "793ac568cd6b81dd0a5b275ba3e8b1a991f8e446eae6205fca85bef6a59c1522",
    "src/validator/operators.rs": "53daa18b1418cfa6020a8a39500a71c11aa618f5ab97f7ce50b3198574815c9f",
    "src/readers/core/tags.rs": "e63dc3bc3340c136b5bec2463ab6dfe073f7c4a5dbad3ca258b4681c55f36ff2",
    "src/arity.rs": "c4c6351bfce7164bce76de337bbd15e210526605d873708234def9de6c2780bf",
}
UPSTREAM_INCLUDED = "pinned upstream license included for review"
UPSTREAM_MISSING = "upstream license still missing"


def parser_headers(root):
    """Read only the pinned comments. Never include source bodies or inferred terms."""
    excerpts = {}
    for label, checksum in PARSER_HEADERS.items():
        path = root / label
        parents = [p for p in reversed(path.parents) if p.is_relative_to(root)]
        for parent in [*parents, path]:
            if parent.is_symlink() or parent.is_junction():
                raise ValueError("Redirected wasmparser header path")
        info = path.lstat()
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
            raise ValueError("Unexpected wasmparser header input")
        with path.open("rb") as stream:
            header = stream.read(PARSER_HEADER_BYTES)
        if hashlib.sha256(header).hexdigest() != checksum:
            raise ValueError(f"Unrecognized wasmparser header in {label}")
        excerpts[f"{label} (source header only)"] = header.decode("ascii")
    return excerpts


def selected_ids(by_id, members, package):
    # Metadata unifies workspace features. Cargo tree resolves the chosen package
    # separately, including proc macros and build scripts but excluding dev edges.
    roots = [key for key in members if by_id[key]["name"] == package]
    if len(roots) != 1:
        raise ValueError(f"expected one workspace member named {package!r}")
    tree = subprocess.check_output(
        ["cargo", "tree", "--locked", "--offline", "--color", "never",
         "--target", TARGET, "--package", package, "--edges", "normal,build",
         "--prefix", "none", "--format", "{p}"], cwd=ROOT,
    ).decode()
    identities = {}
    for key, pkg in by_id.items():
        identities.setdefault((pkg["name"], "v" + pkg["version"]), []).append(key)
    selected = set()
    for line in tree.splitlines():
        # Cargo may append a local path, proc-macro indication or deduplication
        # marker. Never guess when two sources share the same name and version.
        label = tuple(line.split(maxsplit=2)[:2])
        matches = identities.get(label, [])
        if len(matches) != 1:
            raise ValueError(f"unmatched or ambiguous Cargo tree entry {label!r}")
        selected.add(matches[0])
    if roots[0] not in selected:
        raise ValueError("Cargo tree omitted requested workspace member")
    return selected


def packages(metadata, package=None):
    by_id = {pkg["id"]: pkg for pkg in metadata["packages"]}
    members = metadata["workspace_members"]
    if package is not None:
        seen = selected_ids(by_id, members, package)
    else:
        nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
        seen = set()
        pending = list(members)
        while pending:
            key = pending.pop()
            if key not in seen:
                seen.add(key)
                pending.extend(nodes[key]["dependencies"])
    return sorted(
        (by_id[k] for k in seen.difference(members)),
        key=lambda p: (p["name"], p["version"], p["source"] or ""),
    )


def notices(pkg, flags):
    """Collect only packaged documents. Refuse links and paths outside this crate."""
    root = Path(pkg["manifest_path"]).parent
    declared = pkg["license_file"]
    files = {}
    if root.is_symlink() or root.is_junction():
        flags.append("linked crate root")
        return files
    paths = {p for p in root.iterdir() if NOTICE.match(p.name)}
    if declared:
        relative = Path(declared)
        if relative.anchor or ".." in relative.parts or ":" in declared:
            flags.append("unsafe license_file path")
        else:
            paths.add(root / relative)
    pending = sorted(paths)
    while pending:
        path = pending.pop()
        # Check parents first so an intermediate link is never traversed.
        candidates = [p for p in reversed(path.parents) if p.is_relative_to(root)]
        if any(p.is_symlink() or p.is_junction() for p in [*candidates, path]):
            flags.append("linked document skipped")
            continue
        if path.is_dir():
            if path == root or path == root / (declared or "."):
                flags.append("license_file identifies a directory")
            else:
                pending.extend(sorted(path.iterdir()))
        else:
            read_document(root, path, files, flags)
    return files


def read_document(root, path, files, flags):
    label = path.relative_to(root).as_posix()
    try:
        if not path.is_file() or path.stat().st_size > 2**21:
            flags.append(f"missing or oversized document {label}")
            return
        text = path.read_text(encoding="utf-8-sig")
        if not text.strip() or "\0" in text:
            flags.append(f"empty or binary document {label}")
            return
        files[label] = text
    except (OSError, UnicodeError):
        flags.append(f"unreadable document {label}")


def review(pkg, files, flags):
    # These are completeness hints. No license selection or legal inference.
    declared = pkg["license"] or ""
    if not declared:
        flags.append("no SPDX expression")
    elif "/" in declared:
        flags.append("legacy slash expression")
    elif not re.fullmatch(r"(?:MIT|Apache-2\.0)(?: OR (?:MIT|Apache-2\.0))?", declared):
        flags.append("check terms manually")
    content = " ".join(" ".join(files.values()).casefold().split())
    if not files:
        flags.append("no notice files")
    if "MIT" in declared and "permission is hereby granted" not in content:
        flags.append("MIT text not identified")
    if "Apache-2.0" in declared and "apache license version 2.0" not in content:
        flags.append("Apache-2.0 text not identified")
    if not any(COPYRIGHT.search(text) for text in files.values()):
        flags.append("check copyright attribution")


def render(metadata, lock, package=None):
    locked = {
        (row["name"], row["version"], row.get("source")): row.get("checksum")
        for row in tomllib.loads(lock.decode())["package"]
    }
    issues, sections = [], []
    excerpt_scope = ""
    upstream_scope = ""
    external = packages(metadata, package)
    for pkg in external:
        name, version, source = pkg["name"], pkg["version"], pkg["source"]
        title = f"{name} {version}"
        flags = []
        checksum = locked[name, version, source]
        files = {}
        if source and source.startswith("registry+") and checksum:
            files = notices(pkg, flags)
            review(pkg, files, flags)
            # Keep the archive findings. Supplemental texts and attribution
            # are evidence for a reviewer, never an automatic clearance.
            if not files:
                if (name, version, checksum) == ("wasmparser", "0.228.0", PARSER_ARCHIVE):
                    files.update(parser_headers(Path(pkg["manifest_path"]).parent))
                    flags.append("source headers included for attribution only")
                    excerpt_scope = " Includes pinned wasmparser source headers."
                upstream = notice_sources.pinned_documents(name, version, checksum)
                if upstream:
                    files.update(upstream)
                    flags.append(UPSTREAM_INCLUDED)
                    upstream_scope = (" Includes pinned upstream license texts."
                                      " Review flags assess packaged documents first.")
                else:
                    flags.append(UPSTREAM_MISSING)
        else:
            flags.append("non-registry dependency or missing checksum")
        if flags:
            issues.append(f"{title} — " + ", ".join(flags))
        sections.append(f"\n{'=' * 72}\n{title}\nDeclared license: {pkg['license'] or 'unspecified'}"
                        f"\nCargo.lock checksum: {checksum or 'unavailable'}")
        for path, value in sorted(files.items()):
            sections.append(f"\n--- {path} ---\n{value}")
    scope = "default workspace features, including build and dev dependencies"
    if package is not None:
        scope = f"{package}, default features, normal and build dependencies"
    header = [
        "Kestrel third-party notices",
        f"Target: {TARGET} ({scope})",
        f"Cargo.lock SHA-256: {hashlib.sha256(lock).hexdigest()}",
        f"External packages: {len(external)}",
        "Scope: crate root notices, notice directories and declared license files."
        + excerpt_scope + upstream_scope,
        "Review vendored material, assets, native components and the final distribution separately.",
        f"Packages requiring review: {len(issues)}",
    ]
    return "\n".join(header + issues + sections) + "\n", issues


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", help="workspace member to follow, e.g. kestrel-cli")
    args = parser.parse_args()
    lockfile = ROOT / "Cargo.lock"
    lock = lockfile.read_bytes()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
         "--filter-platform", TARGET, "--manifest-path", "Cargo.toml"], cwd=ROOT,
    ))
    if Path(metadata["workspace_root"]).resolve() != ROOT:
        raise ValueError("unexpected workspace root")
    report, issues = render(metadata, lock, args.package)
    if lockfile.read_bytes() != lock:
        raise ValueError("Cargo.lock changed during collection")
    if OUTPUT.parent.is_symlink() or OUTPUT.parent.is_junction():
        raise ValueError("linked output directory")
    OUTPUT.parent.mkdir(exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=OUTPUT.parent, delete_on_close=False) as tmp:
        path = Path(tmp.name)
        tmp.write(report.encode())
        tmp.close()
        path.replace(OUTPUT)
    print(f"out/notices.txt generated. {len(issues)} packages require review.")
    return int(bool(issues))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, KeyError, ValueError, subprocess.CalledProcessError) as error:
        print(f"Notice generation failed. {error}", file=sys.stderr)
        sys.exit(2)
