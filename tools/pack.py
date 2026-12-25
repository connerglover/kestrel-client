"""Pack Kestrel for players, and list versions for the updater.

    python -B tools/pack.py build --game FOLDER [--target TRIPLE]
    python -B tools/pack.py key FILE
    python -B tools/pack.py list --key FILE --note "What is new" [--test]

`build` makes three things in out/pack: the package that the updater uses, a portable
one, and on Windows an installer (it needs NSIS). FOLDER is where Kestrel installed the
official game, which only the add-on's build reads. Nothing of Minecraft is packed.

`key` makes the key that signs the list, and prints what goes into KESTREL_UPDATE_KEY
when building. Keep the file secret: whoever has it can replace everyone's Kestrel.
Builds also need KESTREL_UPDATES, the address where updates.json will be.

`list` adds the packages of this version to out/pack/updates.json and signs it. Put the
older updates.json there first to keep its versions. Uploading is up to you.

Both need OpenSSL 3.
"""
import argparse
import datetime
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "out/pack"
VERSION = re.search(r'\[workspace\.package\]\s*version = "([^"]+)"', (ROOT / "Cargo.toml").read_text())[1]


def run(*command, **more):
    return subprocess.run([str(c) for c in command], check=True, **more)


def system(target):
    """The name that the updater has for a system, such as windows-x86_64."""
    if target:
        name = "windows" if "windows" in target else "macos" if "darwin" in target else "linux"
        return f"{name}-{target.split('-')[0]}"
    name = {"win32": "windows", "darwin": "macos"}.get(sys.platform, "linux")
    return f"{name}-{ {'AMD64': 'x86_64', 'arm64': 'aarch64'}.get(platform.machine(), platform.machine())}"


def notices(target, to):
    """The licenses of everything that is built in."""
    shutil.copytree(ROOT / "LICENSES", to)
    shutil.copy2(ROOT / "mod/ASM-LICENSE.txt", to / "ASM.txt")
    for font in ("Jersey", "Manrope"):
        shutil.copy2(ROOT / f"branding/fonts/{font}-OFL.txt", to)
    host = re.search(r"host: (\S+)", run("rustc", "-vV", capture_output=True, text=True).stdout)[1]
    told = run("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target or host,
               cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout
    told = json.loads(told)
    own = set(told["workspace_members"])
    # Only what ends up in the programs, and not what builds or tests them.
    needs = {n["id"]: [d["pkg"] for d in n["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
             for n in told["resolve"]["nodes"]}
    used, left = set(), [p for p in own if re.search(r"kestrel-(launcher|bridge)[@#]|apps/launcher#|crates/bridge#", p)]
    if len(left) != 2:
        sys.exit("The launcher and the bridge weren't found in the workspace.")
    while left:
        one = left.pop()
        if one not in used:
            used.add(one)
            left += needs[one]
    texts, missing = {}, []
    for p in sorted(told["packages"], key=lambda p: (p["name"], p["version"])):
        if p["id"] in own or p["id"] not in used:
            continue
        name = f"{p['name']} {p['version']} ({p['license'] or 'see its file'})"
        folder = Path(p["manifest_path"]).parent
        files = [f for f in sorted(folder.iterdir()) if f.is_file()
                 and re.match(r"(licen[sc]e|copying|notice|unlicense)", f.name, re.I)]
        if not files:
            missing.append(name)
        for f in files:
            texts.setdefault(f.read_text(encoding="utf-8", errors="replace").strip(), []).append(name)
    parts = [f"{chr(10).join(dict.fromkeys(names))}\n\n{text}" for text, names in texts.items()]
    if missing:
        parts.append("These name their license without bringing its text:\n" + "\n".join(missing))
    line = "\n\n" + "-" * 80 + "\n\n"
    (to / "third-party.txt").write_text(line.join(parts) + "\n", encoding="utf-8")


def pack(folder, to, inside=""):
    """A zip with sorted names and one date, so that the same files give the same zip."""
    with zipfile.ZipFile(to, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for file in sorted(f for f in folder.rglob("*") if f.is_file()):
            about = zipfile.ZipInfo(inside + file.relative_to(folder).as_posix(), (2020, 1, 1, 0, 0, 0))
            about.compress_type = zipfile.ZIP_DEFLATED
            starts = file.name.startswith("kestrel-launcher") or file.suffix == ".sh"
            about.create_system = 3
            about.external_attr = (0o100755 if starts else 0o100644) << 16
            z.writestr(about, file.read_bytes())
    print(f"{to} ({to.stat().st_size / 2**20:.1f} MB)")


def build(options):
    target = ["--target", options.target] if options.target else []
    made_for = system(options.target)
    # Programs would name this computer's folders, and with them its user.
    os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        f"--remap-path-prefix={path}={name}" for path, name in ((Path.home(), "home"), (ROOT, "kestrel")))
    os.environ["CARGO_TARGET_DIR"] = str(ROOT / "target/pack")
    run(sys.executable, "-B", ROOT / "tools/build-client-plugins.py")
    run(sys.executable, "-B", ROOT / "mod/build.py", "--game", options.game, "--release", *target)
    run("cargo", "build", "--locked", "--release", "-p", "kestrel-launcher", *target, cwd=ROOT)
    exe = "kestrel-launcher" + (".exe" if made_for.startswith("windows") else "")
    built = ROOT / "target/pack" / (options.target or "") / "release"
    stage = OUT / "stage"
    shutil.rmtree(stage, ignore_errors=True)
    stage.mkdir(parents=True)
    shutil.copy2(built / exe, stage)
    shutil.copytree(ROOT / "out/mod/addon", stage / "addon")
    notices(options.target, stage / "licenses")
    if made_for.startswith("linux"):
        shutil.copy2(ROOT / "tools/install.sh", stage)
        shutil.copy2(ROOT / "branding/logo/app-icon.svg", stage / "kestrel.svg")
    with zipfile.ZipFile(stage / "addon/kestrel.jar") as jar:
        odd = [n for n in jar.namelist() if n.endswith(".class") and not n.startswith(("kestrel/", "org/objectweb/asm/"))]
        if odd or "kestrel/Trial.class" in jar.namelist():
            sys.exit("The add-on holds something that must not be shipped.")
    for file in (f for f in stage.rglob("*") if f.is_file()):
        if any(str(Path.home()).encode(code) in file.read_bytes() for code in ("utf-8", "utf-16-le")):
            sys.exit(f"{file} names a folder of this computer.")
    name = f"kestrel-{VERSION}-{made_for}"
    pack(stage, OUT / f"{name}.zip")
    if made_for.startswith("windows"):
        run("makensis", "-V2", f"-DVERSION={VERSION}", f"-DSTAGE={stage}", f"-DOUT={OUT / (name + '-setup.exe')}",
            f"-DICON={ROOT / 'apps/launcher/kestrel.ico'}", ROOT / "tools/install.nsi")
        print(OUT / f"{name}-setup.exe")
    (stage / "portable.txt").write_text("Everything that Kestrel keeps is in the folder data beside this file.\n")
    pack(stage, OUT / f"{name}-portable.zip", "Kestrel/")
    shutil.rmtree(stage)


def key(options):
    if options.file.exists():
        sys.exit(f"{options.file} is there already.")
    run("openssl", "genpkey", "-algorithm", "ed25519", "-out", options.file)
    options.file.chmod(0o600)
    print(f"KESTREL_UPDATE_KEY={public(options.file)}")


def public(file):
    der = run("openssl", "pkey", "-in", file, "-pubout", "-outform", "DER", capture_output=True).stdout
    return der[-32:].hex()


def make_list(options):
    place = OUT / "updates.json"
    old = json.loads(place.read_text(encoding="utf-8"))["releases"] if place.exists() else []
    files = {}
    for file in sorted(OUT.glob(f"kestrel-{VERSION}-*.zip")):
        made_for = file.stem.removeprefix(f"kestrel-{VERSION}-")
        if not made_for.endswith("-portable"):
            files[made_for] = {"file": file.name, "sha256": hashlib.sha256(file.read_bytes()).hexdigest()}
    if not files:
        sys.exit(f"There are no packages of {VERSION} in {OUT}.")
    one = {"version": VERSION, "test": options.test, "date": datetime.date.today().isoformat(),
           "notes": options.note, "files": files}
    releases = [one] + [r for r in old if r["version"] != VERSION]
    text = json.dumps({"kestrel": 1, "releases": releases}, indent=2, ensure_ascii=False) + "\n"
    with tempfile.TemporaryDirectory() as folder:
        # OpenSSL only signs with this kind of key from a file.
        plain = Path(folder) / "list"
        plain.write_bytes(text.encode())
        sign = run("openssl", "pkeyutl", "-sign", "-inkey", options.key, "-rawin", "-in", plain,
                   capture_output=True).stdout
    place.write_bytes(text.encode())
    place.with_name("updates.json.sig").write_text(sign.hex() + "\n")
    print(f"{place} has {VERSION} for {', '.join(files)}. Its key is {public(options.key)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    kinds = parser.add_subparsers(required=True)
    one = kinds.add_parser("build")
    one.add_argument("--game", type=Path, required=True)
    one.add_argument("--target")
    one.set_defaults(run=build)
    one = kinds.add_parser("key")
    one.add_argument("file", type=Path)
    one.set_defaults(run=key)
    one = kinds.add_parser("list")
    one.add_argument("--key", type=Path, required=True)
    one.add_argument("--note", action="append", required=True)
    one.add_argument("--test", action="store_true")
    one.set_defaults(run=make_list)
    options = parser.parse_args()
    options.run(options)


if __name__ == "__main__":
    main()
