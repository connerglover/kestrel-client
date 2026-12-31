"""Pack Sparrow for players, and list versions for the updater.

    python -B tools/pack.py build [--addon FOLDER] [--ready] [--target TRIPLE]
    python -B tools/pack.py programs [--target TRIPLE]
    python -B tools/pack.py fresh
    python -B tools/pack.py jar
    python -B tools/pack.py key FILE
    python -B tools/pack.py list --key FILE --note "What is new" [--test]

`build` puts everything for one system in out/pack: a portable package, and
- on Windows the one that the updater uses, an installer (it needs NSIS) and, with the
  Windows SDK, an MSIX for the Microsoft Store
- on Linux the one that the updater uses and an AppImage (it needs mksquashfs)
- on a Mac, where it has to run, a disk image (it needs dmgbuild)
The add-on is built too, unless FOLDER has one that `mod/build.py --no-library` made.
Nothing of Minecraft is packed. docs/shipping.md has what signing needs.

`programs` only compiles, into out/programs, and `build --ready` packs what is there. `fresh` is for GitHub's machines, see there.

`jar` makes the one file for other launchers out of the packages for all systems, which have to
be in out/pack.

`key` makes the key that signs the list, and prints what goes into KESTREL_UPDATE_KEY
when building. Keep the file secret: whoever has it can replace everyone's Sparrow.
Builds also need KESTREL_UPDATES, the address where updates.json will be.

`list` adds the packages of this version to out/pack/updates.json and signs it. Put the
older updates.json there first to keep its versions. Uploading is up to you.

`key` and `list` need OpenSSL 3.
"""
import argparse
import datetime
import hashlib
import io
import json
import os
import platform
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "out/pack"
VERSION = re.search(r'\[workspace\.package\]\s*version = "([^"]+)"', (ROOT / "Cargo.toml").read_text())[1]
# What makes an AppImage start, pinned.
RUNTIME = ("https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64",
           "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d")
MAC = ("aarch64-apple-darwin", "x86_64-apple-darwin")


def run(*command, **more):
    return subprocess.run([str(c) for c in command], check=True, **more)


def system(target):
    """The name that the updater has for a system, such as windows-x86_64."""
    if target:
        name = "windows" if "windows" in target else "macos" if "darwin" in target else "linux"
        return f"{name}-{target.split('-')[0]}"
    if sys.platform == "darwin":
        return "macos-universal"
    name = {"win32": "windows"}.get(sys.platform, "linux")
    return f"{name}-{ {'AMD64': 'x86_64', 'arm64': 'aarch64'}.get(platform.machine(), platform.machine())}"


def notices(target, to):
    """The licenses of everything that is built in."""
    shutil.copytree(ROOT / "LICENSES", to)
    shutil.copy2(ROOT / "mod/ASM-LICENSE.txt", to / "ASM.txt")
    shutil.copy2(ROOT / "crates/sky/data/LICENSE-Odin", to / "Odin.txt")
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
    # Reading controllers is built in from SDL's own source, which only its build script names.
    sdl = next(p for p in told["packages"] if p["name"] == "sdl3-src")
    shutil.copy2(Path(sdl["manifest_path"]).parent / "SDL/LICENSE.txt", to / "SDL.txt")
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


def pack(folder, to, portable=False):
    """A zip with sorted names and one date, so that the same files give the same zip."""
    inside = "Sparrow/" if portable else ""
    with zipfile.ZipFile(to, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        if portable:
            z.writestr(zipfile.ZipInfo(inside + "portable.txt", (2020, 1, 1, 0, 0, 0)), PORTABLE)
        for file in sorted(f for f in folder.rglob("*") if f.is_file()):
            about = zipfile.ZipInfo(inside + file.relative_to(folder).as_posix(), (2020, 1, 1, 0, 0, 0))
            about.compress_type = zipfile.ZIP_DEFLATED
            starts = file.name.startswith("kestrel-launcher") or file.suffix == ".sh"
            about.create_system = 3
            about.external_attr = (0o100755 if starts else 0o100644) << 16
            z.writestr(about, file.read_bytes())
    print(f"{to} ({to.stat().st_size / 2**20:.1f} MB)")


def appimage(stage, to):
    """One file that starts on its own. The launcher finds what it needs beside itself."""
    kept = ROOT / "out/tools/appimage-runtime"
    if not kept.exists():
        kept.parent.mkdir(parents=True, exist_ok=True)
        request = urllib.request.Request(RUNTIME[0], headers={"User-Agent": "kestrel-build"})
        with urllib.request.urlopen(request, timeout=120) as reply:
            kept.write_bytes(reply.read())
    start = kept.read_bytes()
    if hashlib.sha256(start).hexdigest() != RUNTIME[1]:
        sys.exit(f"{kept} isn't the runtime that was expected. Delete it to get it again.")
    with tempfile.TemporaryDirectory() as folder:
        inside = Path(folder) / "Sparrow"
        shutil.copytree(stage, inside, ignore=shutil.ignore_patterns("install.sh"))
        (inside / "kestrel-launcher").chmod(0o755)
        (inside / "AppRun").symlink_to("kestrel-launcher")
        (inside / ".DirIcon").symlink_to("kestrel.svg")
        (inside / "kestrel.desktop").write_text(
            "[Desktop Entry]\nType=Application\nName=Sparrow\nComment=Play Minecraft 1.8.9\n"
            f"Exec=kestrel-launcher\nIcon=kestrel\nCategories=Game;\nX-AppImage-Version={VERSION}\n")
        files = Path(folder) / "files"
        run("mksquashfs", inside, files, "-root-owned", "-noappend", "-no-xattrs", "-quiet", "-no-progress",
            "-comp", "zstd", "-Xcompression-level", "19", "-mkfs-time", "0", "-all-time", "0")
        to.write_bytes(start + files.read_bytes())
    to.chmod(0o755)
    print(f"{to} ({to.stat().st_size / 2**20:.1f} MB)")


def installer(stage, to):
    run("makensis", "-V2", f"-DVERSION={VERSION}", f"-DFILES={stage / '*'}", f"-DOUT={to}",
        f"-DICON={ROOT / 'apps/launcher/kestrel.ico'}", ROOT / "tools/install.nsi")
    print(to)


def store_version(version):
    """The Store wants four numbers. The first can't be 0 and the last has to be."""
    number, _, test = version.partition("-")
    major, minor, patch = map(int, number.split("."))
    # shortcut: tests of one version are only told apart by their number, so don't go
    # from dev.3 to beta.1. Give the next version a new patch number instead.
    count = int(test.rpartition(".")[2]) if test else 99
    if not (0 < count < 99 or not test):
        sys.exit(f"{version} needs a test number from 1 to 98.")
    return f"{major + 1}.{minor}.{patch * 100 + count}.0"


def msix(stage, to):
    """For the Microsoft Store, which signs it. It can't be installed before that."""
    kits = Path(os.environ.get("ProgramFiles(x86)", "")) / "Windows Kits/10/bin"
    found = sorted(kits.glob("10.*/x64/makeappx.exe"))
    if not found:
        return print("Without an MSIX, which needs the Windows SDK.")
    make, resources = found[-1], found[-1].with_name("makepri.exe")
    own = os.environ.get
    words = {"NAME": own("KESTREL_STORE_NAME") or "Kestrel.Test", "VERSION": store_version(VERSION),
             "PUBLISHER": own("KESTREL_STORE_PUBLISHER") or "CN=Kestrel Test",
             "SHOWN": own("KESTREL_STORE_SHOWN") or "Kestrel Test"}
    with tempfile.TemporaryDirectory() as folder:
        inside = Path(folder) / "Sparrow"
        shutil.copytree(stage, inside)
        for picture in (ROOT / "tools/msix").glob("*.png"):
            shutil.copy2(picture, inside)
        text = (ROOT / "tools/msix/AppxManifest.xml").read_text(encoding="utf-8")
        for name, value in words.items():
            text = text.replace(f"{{{name}}}", value.replace("&", "&amp;").replace('"', "&quot;").replace("<", "&lt;"))
        (inside / "AppxManifest.xml").write_text(text, encoding="utf-8")
        config = Path(folder) / "pri.xml"
        run(resources, "createconfig", "/cf", config, "/dq", "en-US", "/pv", "10.0.0", "/o", stdout=subprocess.DEVNULL)
        run(resources, "new", "/pr", inside, "/cf", config, "/of", inside / "resources.pri",
            "/mn", inside / "AppxManifest.xml", "/o", stdout=subprocess.DEVNULL)
        run(make, "pack", "/o", "/h", "SHA256", "/d", inside, "/p", to, stdout=subprocess.DEVNULL)
    print(to)


def mac_app(stage, folder):
    """Sparrow.app, signed for whoever KESTREL_MAC_SIGN names. Without it only this computer trusts it."""
    app = folder / "Sparrow.app"
    inside = app / "Contents"
    (inside / "MacOS").mkdir(parents=True)
    shutil.copy2(stage / "kestrel-launcher", inside / "MacOS")
    shutil.copytree(stage / "addon", inside / "Resources/addon")
    shutil.copytree(stage / "licenses", inside / "Resources/licenses")
    shutil.copy2(ROOT / "tools/dmg/kestrel.icns", inside / "Resources")
    with open(inside / "Info.plist", "wb") as f:
        plistlib.dump({
            "CFBundleIdentifier": "io.github.connerglover.kestrel", "CFBundleName": "Sparrow",
            "CFBundleExecutable": "kestrel-launcher", "CFBundleIconFile": "kestrel", "CFBundlePackageType": "APPL",
            "CFBundleInfoDictionaryVersion": "6.0", "CFBundleShortVersionString": VERSION.partition("-")[0],
            "CFBundleVersion": store_version(VERSION).removesuffix(".0"), "LSMinimumSystemVersion": "11.0",
            "LSApplicationCategoryType": "public.app-category.games", "NSHighResolutionCapable": True,
        }, f)
    for part in (*(inside / "Resources/addon").glob("*.dylib"), app):
        mac_sign(part)
    return app


def mac_sign(file):
    who = os.environ.get("KESTREL_MAC_SIGN")
    run("codesign", "--force", "--sign", who or "-", *(["--options", "runtime", "--timestamp"] if who else []), file)


def notary():
    """What Apple's check of finished apps needs: a key file, its name and who gave it out."""
    names = {"--key": "KESTREL_NOTARY_KEY", "--key-id": "KESTREL_NOTARY_ID", "--issuer": "KESTREL_NOTARY_ISSUER"}
    found = [(flag, os.environ.get(name)) for flag, name in names.items()]
    return [x for pair in found for x in pair] if all(value for _, value in found) else None


def mac(stage, name):
    place = OUT / "mac"
    shutil.rmtree(place, ignore_errors=True)
    (place / "Sparrow").mkdir(parents=True)
    app = mac_app(stage, place / "Sparrow")
    image = OUT / f"{name}.dmg"
    image.unlink(missing_ok=True)
    here = ROOT / "tools/dmg"
    run(sys.executable, "-m", "dmgbuild", "-s", here / "settings.py", "-D", f"app={app}", "-D", f"here={here}",
        "Sparrow", image)
    if os.environ.get("KESTREL_MAC_SIGN"):
        mac_sign(image)
    if notary():
        # Apple's answer covers the app inside too, so it only has to look once.
        run("xcrun", "notarytool", "submit", image, *notary(), "--wait", "--timeout", "30m")
        run("xcrun", "stapler", "staple", image)
        run("xcrun", "stapler", "staple", app)
    print(image)
    (place / "Sparrow/portable.txt").write_text(PORTABLE)
    # Python's zip would lose what the signature needs.
    portable = OUT / f"{name}-portable.zip"
    portable.unlink(missing_ok=True)
    run("ditto", "-c", "-k", "--keepParent", place / "Sparrow", portable)
    print(portable)
    shutil.rmtree(place)


PORTABLE = "Everything that Sparrow keeps is in the folder data beside this file.\n"


def fresh(_):
    """Cargo goes by the dates of files, and a new checkout has only new ones. Give those that
    are the same as in the kept build an old date, so that only the changed parts are built."""
    kept = ROOT / "target/pack/sources.json"
    before = json.loads(kept.read_text()) if kept.exists() else {}
    listed = run("git", "ls-files", "-sz", cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout
    now = {name: about for about, name in (line.split("\t") for line in listed.split("\0") if line)}
    same = [name for name, about in now.items() if before.get(name) == about]
    for name in same:
        os.utime(ROOT / name, (10**9, 10**9))
    kept.parent.mkdir(parents=True, exist_ok=True)
    kept.write_text(json.dumps(now))
    print(f"{len(same)} of {len(now)} files are as they were.")


def programs(options):
    """The launcher and the library for the game, compiled together since they share most parts."""
    target = options.target
    # Programs would name this computer's folders, and with them its user.
    os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        f"--remap-path-prefix={path}={name}" for path, name in ((Path.home(), "home"), (ROOT, "kestrel")))
    # SDL's asserts would name them too. The name of the function takes the place of the file's.
    for flags in ("CFLAGS", "CXXFLAGS", "OBJCFLAGS"):
        os.environ[flags] = f"{os.environ.get(flags, '')} -DSDL_ASSERT_FILE=SDL_FUNCTION".strip()
    os.environ["CARGO_TARGET_DIR"] = str(ROOT / "target/pack")
    os.environ.setdefault("MACOSX_DEPLOYMENT_TARGET", "11.0")
    run("cargo", "build", "--locked", "--release", "-p", "kestrel-launcher", "-p", "kestrel-bridge",
        *(["--target", target] if target else []), cwd=ROOT)
    made_for = system(target)
    names = (("kestrel-launcher.exe", "kestrel_bridge.dll") if made_for.startswith("windows") else
             ("kestrel-launcher", "libkestrel_bridge.dylib" if made_for.startswith("macos") else "libkestrel_bridge.so"))
    place = ROOT / "out/programs" / (target or made_for)
    shutil.rmtree(place, ignore_errors=True)
    place.mkdir(parents=True)
    for name in names:
        shutil.copy2(ROOT / "target/pack" / (target or "") / "release" / name, place)
    notices(target, place / "licenses")


def build(options):
    made_for = system(options.target)
    if made_for.startswith("macos") and sys.platform != "darwin":
        sys.exit("Packages for a Mac can only be made on one.")
    # One build for both kinds of Macs. Mojang's Java for the game is only for Intel.
    targets = MAC if made_for.startswith("macos") else (options.target,)
    if not options.addon:
        run(sys.executable, "-B", ROOT / "tools/build-client-plugins.py")
        run(sys.executable, "-B", ROOT / "mod/build.py", "--no-library")
    if not options.ready:
        for one in targets:
            programs(argparse.Namespace(target=one))
    places = [ROOT / "out/programs" / (one or made_for) for one in targets]
    launchers = [next(place.glob("kestrel-launcher*")) for place in places]
    bridges = [next(place.glob("*kestrel_bridge.*")) for place in places]
    exe = launchers[0].name
    stage = OUT / "stage"
    shutil.rmtree(stage, ignore_errors=True)
    stage.mkdir(parents=True)
    shutil.copytree(options.addon or ROOT / "out/mod/addon", stage / "addon")
    if made_for.startswith("macos"):
        run("lipo", "-create", "-output", stage / exe, *launchers)
        run("lipo", "-create", "-output", stage / "addon/libkestrel_bridge.dylib", *bridges)
        # Apple's linker writes the folder it was built in as the library's name.
        run("install_name_tool", "-id", "@rpath/libkestrel_bridge.dylib", stage / "addon/libkestrel_bridge.dylib")
    else:
        shutil.copy2(launchers[0], stage)
        shutil.copy2(bridges[0], stage / "addon")
    shutil.copytree(places[0] / "licenses", stage / "licenses")
    if made_for.startswith("linux"):
        shutil.copy2(ROOT / "tools/install.sh", stage)
        shutil.copy2(ROOT / "branding/logo/app-icon.svg", stage / "kestrel.svg")
    with zipfile.ZipFile(stage / "addon/kestrel.jar") as jar:
        odd = [n for n in jar.namelist() if n.endswith(".class") and not n.startswith(("kestrel/", "org/objectweb/asm/"))]
        if odd or "kestrel/Trial.class" in jar.namelist():
            sys.exit("The add-on holds something that must not be shipped.")
    for file in (f for f in stage.rglob("*") if f.is_file()):
        held = file.read_bytes()
        for at in (held.find(str(Path.home()).encode(code)) for code in ("utf-8", "utf-16-le")):
            if at >= 0:
                sys.exit(f"{file} names a folder of this computer: {held[at:at + 160]}")
    name = f"kestrel-{VERSION}-{made_for}"
    if made_for.startswith("macos"):
        mac(stage, name)
        return shutil.rmtree(stage)
    # Each takes a while on its own, and none of them changes what is in `stage`.
    with ThreadPoolExecutor() as pool:
        jobs = [pool.submit(pack, stage, OUT / f"{name}.zip"),
                pool.submit(pack, stage, OUT / f"{name}-portable.zip", portable=True)]
        if made_for.startswith("windows"):
            jobs += [pool.submit(installer, stage, OUT / f"{name}-setup.exe"),
                     pool.submit(msix, stage, OUT / f"{name}.msix")]
        else:
            jobs.append(pool.submit(appimage, stage, OUT / f"{name}.AppImage"))
        for job in jobs:
            job.result()
    shutil.rmtree(stage)


def jar(_):
    """The add-on for other launchers. `Agent.java` unpacks what its system needs."""
    name = f"kestrel-{VERSION}"
    windows, linux, mac = (zipfile.ZipFile(OUT / f"{name}-{one}.zip")
                           for one in ("windows-x86_64", "linux-x86_64", "macos-universal-portable"))
    library = "libkestrel_bridge.dylib"
    files = {n: linux.read(n) for n in linux.namelist()
             if n.startswith(("addon/plugins/", "addon/libkestrel_bridge")) and not n.endswith("/")}
    files["addon/kestrel_bridge.dll"] = windows.read("addon/kestrel_bridge.dll")
    files[f"addon/{library}"] = mac.read(f"Sparrow/Sparrow.app/Contents/Resources/addon/{library}")
    whole = hashlib.sha256()
    for path, held in sorted(files.items()):
        whole.update(f"{path} {len(held)} ".encode() + held)
    files |= {f"META-INF/{n}": linux.read(n) for n in linux.namelist() if n.startswith("licenses/") and n[-1] != "/"}
    to = OUT / f"{name}.jar"
    with zipfile.ZipFile(io.BytesIO(linux.read("addon/kestrel.jar"))) as own:
        files |= {n: own.read(n) for n in own.namelist()}
    manifest = "META-INF/MANIFEST.MF"
    first = files.pop(manifest).rstrip() + f"\nKestrel-Files: {whole.hexdigest()[:16]}\n\n".encode()
    with zipfile.ZipFile(to, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for path, held in [(manifest, first), *sorted(files.items())]:
            about = zipfile.ZipInfo(path, (2020, 1, 1, 0, 0, 0))
            about.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(about, held)
    print(f"{to} ({to.stat().st_size / 2**20:.1f} MB)")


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
            files[made_for] = file
    for file in OUT.glob(f"kestrel-{VERSION}-*.AppImage"):
        files[file.stem.removeprefix(f"kestrel-{VERSION}-") + "-appimage"] = file
    if not files:
        sys.exit(f"There are no packages of {VERSION} in {OUT}.")
    one = {"version": VERSION, "test": options.test, "date": datetime.date.today().isoformat(),
           "notes": options.note, "files": {
               made_for: {"file": options.at + file.name, "sha256": hashlib.sha256(file.read_bytes()).hexdigest()}
               for made_for, file in files.items()}}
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
    one.add_argument("--addon", type=Path)
    one.add_argument("--ready", action="store_true", help="pack what `programs` made before")
    one.add_argument("--target")
    one.set_defaults(run=build)
    one = kinds.add_parser("programs")
    one.add_argument("--target")
    one.set_defaults(run=programs)
    one = kinds.add_parser("fresh")
    one.set_defaults(run=fresh)
    one = kinds.add_parser("jar")
    one.set_defaults(run=jar)
    one = kinds.add_parser("key")
    one.add_argument("file", type=Path)
    one.set_defaults(run=key)
    one = kinds.add_parser("list")
    one.add_argument("--key", type=Path, required=True)
    one.add_argument("--note", action="append", required=True)
    one.add_argument("--test", action="store_true")
    one.add_argument("--at", default="", help="address of the packages, if they aren't beside the list")
    one.set_defaults(run=make_list)
    options = parser.parse_args()
    options.run(options)


if __name__ == "__main__":
    main()
