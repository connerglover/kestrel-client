"""Build Kestrel's add-on for the official Minecraft 1.8.9.

    python -B mod/build.py --game FOLDER [--trial] [--release] [--target TRIPLE]

FOLDER is where Kestrel installed the game. The result goes to out/mod/addon.
Readable names and the renamed game are only used here, on this computer. The
finished add-on holds Kestrel's own classes and the ASM library, nothing from
Minecraft.
"""
import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "out" / "mod"
GAME = "3870888a6c3d349d3771a3e9d16c9bf5e076b908"
# Pinned build tools.
TOOLS = {
    "names.jar": (
        "https://maven.legacyfabric.net/net/legacyfabric/yarn/1.8.9+build.604/yarn-1.8.9+build.604-mergedv2.jar",
        "b821eb72c52fa624e7a91ff98633f195939edb12a09b68e5f70954105eb035c1",
    ),
    "remapper.jar": (
        "https://maven.fabricmc.net/net/fabricmc/tiny-remapper/0.15.0/tiny-remapper-0.15.0-fat.jar",
        "ca93f562ab05daea928c7b89a355188c068d6154c9f7f485e8704dbaf35bfd44",
    ),
    "asm.jar": (
        "https://repo1.maven.org/maven2/org/ow2/asm/asm/9.8/asm-9.8.jar",
        "876eab6a83daecad5ca67eb9fcabb063c97b5aeb8cf1fca7a989ecde17522051",
    ),
}


def tool(name):
    url, expected = TOOLS[name]
    path = OUT / "tools" / name
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        request = urllib.request.Request(url, headers={"User-Agent": "kestrel-build"})
        with urllib.request.urlopen(request, timeout=120) as reply:
            path.write_bytes(reply.read())
    found = hashlib.sha256(path.read_bytes()).hexdigest()
    if found != expected:
        raise SystemExit(f"{name} has SHA-256 {found}, not {expected}. Delete {path} to get it again.")
    return path


def java(name):
    home = os.environ.get("JAVA_HOME")
    found = shutil.which(name, path=str(Path(home) / "bin") if home else None) or shutil.which(name)
    if not found:
        raise SystemExit(f"Install a Java development kit, 9 or newer ({name} is missing).")
    return found


def run(*command):
    subprocess.run([str(c) for c in command], check=True)


def main():
    options = argparse.ArgumentParser()
    options.add_argument("--game", type=Path, required=True)
    options.add_argument("--trial", action="store_true", help="include the self-running test")
    options.add_argument("--release", action="store_true")
    options.add_argument("--target", help="build for another system, such as x86_64-pc-windows-gnu")
    options = options.parse_args()

    client = options.game / "versions/1.8.9/client.jar"
    if hashlib.sha1(client.read_bytes()).hexdigest() != GAME:
        raise SystemExit("That is not the official 1.8.9 game.")
    remapper, asm = tool("remapper.jar"), tool("asm.jar")
    names = OUT / "tools/names.tiny"
    with zipfile.ZipFile(tool("names.jar")) as z:
        names.write_bytes(z.read("mappings/mappings.tiny"))
    named = OUT / "tools/named.jar"
    if not named.exists():
        run(java("java"), "-jar", remapper, client, named, names, "official", "named")

    work = OUT / "work"
    shutil.rmtree(work, ignore_errors=True)
    (work / "classes").mkdir(parents=True)
    libraries = [str(p) for p in (options.game / "libraries").rglob("*.jar") if "natives" not in p.name]
    path = os.pathsep.join([str(named), str(asm), *libraries])
    sources = sorted((ROOT / "mod/src").rglob("*.java"))
    if options.trial:
        sources += sorted((ROOT / "mod/trial").rglob("*.java"))
    run(java("javac"), "--release", "8", "-Xlint:-options", "-nowarn", "-encoding", "UTF-8",
        "-cp", path, "-d", work / "classes", *sources)
    with zipfile.ZipFile(work / "named.jar", "w") as z:
        for file in sorted((work / "classes").rglob("*.class")):
            z.write(file, file.relative_to(work / "classes").as_posix())
    run(java("java"), "-jar", remapper, work / "named.jar", work / "plain.jar", names,
        "named", "official", named, *libraries)

    addon = OUT / "addon"
    (addon / "plugins").mkdir(parents=True, exist_ok=True)
    manifest = "Manifest-Version: 1.0\nPremain-Class: kestrel.Agent\n\n"
    with zipfile.ZipFile(addon / "kestrel.jar", "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("META-INF/MANIFEST.MF", manifest)
        z.write(ROOT / "mod/ASM-LICENSE.txt", "ASM-LICENSE.txt")
        for icon in sorted((ROOT / "mod/icon").glob("*.png")):
            z.write(icon, f"kestrel/{icon.name}")
        for source, prefix in ((work / "plain.jar", "kestrel/"), (asm, "org/objectweb/asm/")):
            with zipfile.ZipFile(source) as inner:
                for name in sorted(inner.namelist()):
                    if name.startswith(prefix) and name.endswith(".class"):
                        z.writestr(name, inner.read(name))

    profile = ["--release"] if options.release else []
    if options.trial:
        profile += ["--features", "kestrel-bridge/record"]
    if options.target:
        profile += ["--target", options.target]
    run("cargo", "build", "--locked", "-p", "kestrel-bridge", "--manifest-path", ROOT / "Cargo.toml", *profile)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    built = target / (options.target or "") / ("release" if options.release else "debug")
    made_for = options.target or {"nt": "windows"}.get(os.name, sys.platform)
    library = ("kestrel_bridge.dll" if "windows" in made_for else
               "libkestrel_bridge.dylib" if "darwin" in made_for else "libkestrel_bridge.so")
    for old in addon.glob("*kestrel_bridge.*"):
        old.unlink()
    shutil.copy2(built / library, addon)
    plugins = sorted((ROOT / "out/plugins/client").glob("*.wasm"))
    if not plugins:
        print("Without plugins. Run tools/build-client-plugins.py first to include them.")
    for old in (addon / "plugins").glob("*.wasm"):
        old.unlink()
    for file in plugins:
        shutil.copy2(file, addon / "plugins")
    print(addon)


if __name__ == "__main__":
    main()
