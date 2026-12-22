"""Smoke-test a trusted local Windows CLI ZIP, launching a new process per command.

Supply the SHA-256 of a separately trusted build. This executes native code with
the current user's privileges. A matching digest does not establish trust.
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
import tempfile
from zipfile import BadZipFile, ZipFile

if __package__:
    from . import package_dev, verify_dev
else:
    import package_dev
    import verify_dev


ROOT = "portable profiles"
STYLE = b"/* PRIVATE_MARKER */\n#fps { color: #f1aa44; }\n#keys { x: 44px; y: 72px; }\n"


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def selective_styles(help_text):
    # Older development packages only advertise whole-style exchange.
    lines = [line.split() for line in help_text.splitlines()]
    commands = (b"export-style ROOT", b"preview-style", b"import-style ROOT NAME")
    signatures = [(b"kestrel " + cmd + b" [fps|keys]").split() for cmd in commands]
    supported = [any(line[:len(sig)] == sig for line in lines) for sig in signatures]
    require(not any(supported) or all(supported), "Incomplete selective style help")
    return all(supported)


def selected_kss(data, selection):
    doc = json.loads(data, object_pairs_hook=verify_dev.unique_object)
    require(isinstance(doc, dict) and set(doc) == {"format", "selection", "kss"}
            and doc["format"] == "kestrel.style.v2" and doc["selection"] == selection
            and isinstance(doc["kss"], str)
            and re.fullmatch(r"\s*#" + selection + r"\s*\{[^{}]+\}\s*", doc["kss"])
            and "PRIVATE_MARKER" not in doc["kss"], "Invalid selective style exchange")
    return doc["kss"].encode()


def check_host(run, help_text):
    lines = [line.split() for line in help_text.splitlines()
             if line.split()[:2] == [b"kestrel", b"check-host"]]
    if not lines:
        print("Host declaration checks skipped. CLI help does not advertise check-host.")
        return
    require(len(lines) == 1 and lines[0][2:3] == [b"hud|world"], "Incomplete host check help")

    # Synthetic claims only. No provider, installation or credentials are involved.
    hooks = ("OfflineRights", "NativeSession", "WorldPersistence", "ResourcePacks",
             "TrustedActions", "FrameSnapshots", "SharedHud", "Disconnect")
    revision = {"major": 1, "minor": 0}

    def offer(names, game="1.8.9"):
        return json.dumps({
            "schema": 1, "edition": "Java", "game_version": game,
            "runtime": "NativeRust", "abi": revision,
            "capabilities": [{"name": name, "version": revision} for name in names],
        }).encode()

    for mode, names in (("hud", hooks), ("world", (*hooks, "WorldGraph"))):
        reply = run("check-host", mode, data=offer(names))
        require(reply.splitlines() == [
            b"Declarations match. Host unverified. Gameplay and sign-in unavailable."
        ], "Invalid host check response")
    run("check-host", "hud", data=offer(hooks, "1.8.8"),
        diagnostic=b"Kestrel: Incompatible host declarations: Game")
    run("check-host", "world", data=offer(hooks),
        diagnostic=b"Kestrel: Incompatible host declarations: Missing(WorldGraph)")
    run("check-host", "hud", data=b'{"PRIVATE_MARKER":',
        diagnostic=b"Kestrel: invalid host offer")
    print("Passed offline HUD and world declaration checks. Host remains unverified.")


def check_reparent(run, work, help_text):
    lines = [line.split() for line in help_text.splitlines()
             if line.split()[:2] == [b"kestrel", b"reparent"]]
    if not lines:
        print("Reparent checks skipped. CLI help does not advertise reparent.")
        return
    require(len(lines) == 1 and lines[0][2:5] == [b"ROOT", b"ID", b"PARENT|none"],
            "Incomplete reparent help")

    root = "reparent profiles"
    manifest = work / root / "manifest.json"
    alternate = STYLE.replace(b"#f1aa44", b"#2468ac")
    changed = STYLE.replace(b"#f1aa44", b"#abcdef")

    def rows():
        return [line.strip() for line in run("list", root).splitlines()]

    run("init", root)
    run("apply", root, data=STYLE)
    run("create", root, "Alternate")
    run("select", root, "2")
    run("apply", root, data=alternate)
    run("create", root, "Child", "1")
    run("select", root, "3")
    require(run("show", root) == STYLE, "Initial parent style mismatch")

    run("reparent", root, "3", "2")
    require(rows() == [b"1  Default", b"2  Alternate", b"* 3  Child (parent 2)"],
            "Reparent changed profile links or selection")
    require(run("show", root) == alternate, "Reparented child lost inherited style")
    before = manifest.read_bytes()
    run("reparent", root, "2", "3", reject=True)
    require(manifest.read_bytes() == before, "Rejected cycle changed profiles")

    run("select", root, "2")
    run("apply", root, data=changed)
    run("select", root, "3")
    require(run("show", root) == changed, "Reparented child stopped inheriting")
    run("reparent", root, "3", "none")
    require(rows() == [b"1  Default", b"2  Alternate", b"* 3  Child"],
            "Detach changed profile links or selection")
    run("select", root, "2")
    run("apply", root, data=STYLE)
    run("select", root, "3")
    require(run("show", root) == changed, "Detached style did not persist")
    print("Passed profile reparenting, cycle rejection and detached style persistence")


def server_probe_supported(help_text):
    if b"--server" not in help_text:
        return False
    signatures = [line.split()[:6] for line in help_text.splitlines()
                  if b"--server" in line and line.split()[:2] == [b"kestrel", b"probe"]]
    require(len(signatures) == 1 and signatures[0][:4] == [b"kestrel", b"probe", b"ROOT", b"OUTPUT.bmp"]
            and signatures[0][4:] in ([b"[--server", b"CONTEXT]"], [b"--server", b"CONTEXT"]),
            "Incomplete server probe help")
    return True


def check_server_probes(run, work, probe_state):
    reasons = {
        "unknown": "Unknown destination. Server rules are unverified.",
        "proxy": "Proxy destination. The final server is unverified.",
        "changed": "Changed destination. Previous permissions no longer apply.",
        "hypixel": "Hypixel rules apply in lobbies too. Kestrel is awaiting feature review.",
        "minemen": "Minemen Club prohibits unfair advantages. Display permissions are unverified.",
        "bedwars-practice": "Bedwars Practice modification rules are unverified.",
        "unsupported": "Unsupported destination. No applicable policy is available.",
        "expired": "Expired server policy. Review the current rules before use.",
    }
    saved = probe_state()
    safety = work / ROOT / "safety"
    # Unlike a normal probe, a denied probe must not even open a display lease.
    stamp = safety.stat().st_mtime_ns if safety.exists() else None
    for context, reason in reasons.items():
        warning = (reason + " Optional displays are disabled.").encode()
        output = work / f"denied-{context}.bmp"
        run("probe", ROOT, output.name, "--server", context, diagnostic=b"Kestrel: " + warning)
        require(not output.exists() and probe_state() == saved
                and (stamp is None or safety.stat().st_mtime_ns == stamp),
                "Restricted probe created output or changed profiles")
        # Reopen the same profile in a fresh process after every denial.
        review = run("server-policy", ROOT, context)
        require(review.splitlines() == [
            b"Profile displays: both", b"Eligible displays: off", warning,
            b"Offline review only. Rules can change and server penalties remain possible.",
        ] and probe_state() == saved, "Invalid offline server policy response")
    print("Passed offline probe refusal and profile restart for all eight server contexts")


def extract(path, expected):
    manifest, digest = verify_dev.verify(path, expected)
    require(os.name == "nt", "The packaged CLI requires Windows")
    # Extract only a bounded immutable snapshot matching the verified digest.
    # A changed input must never be fed to ZipFile or the process launcher.
    with path.open("rb") as stream:
        snapshot = stream.read(verify_dev.MAX_ARCHIVE + 1)
    require(len(snapshot) <= verify_dev.MAX_ARCHIVE and sha256(snapshot).hexdigest() == digest,
            "Archive changed after verification")
    out = package_dev.ROOT / "out"
    out.mkdir(exist_ok=True)
    package_dev.local_stat(out, directory=True)
    work = Path(tempfile.mkdtemp(prefix="smoke-cli-", dir=out))
    package_dev.local_stat(work, directory=True)
    with ZipFile(BytesIO(snapshot)) as archive:
        for name in [*manifest["files"], "manifest.json"]:
            dest = work / name  # Exact allowlist checked by verify_dev.
            dest.parent.mkdir(exist_ok=True)
            with archive.open(name) as source, dest.open("xb") as target:
                file_digest = package_dev.digest(source, target)
            if name != "manifest.json":
                require(file_digest == manifest["files"][name]["sha256"], "Payload changed")
    print(f"Verified ZIP {digest} in out/{work.name}", flush=True)
    return work


def smoke(work, gpu):
    exe = work / "kestrel.exe"
    env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR", "SystemDrive") if k in os.environ}
    env.update(TEMP=str(work), TMP=str(work))

    def run(*args, data=b"", reject=False, diagnostic=None):
        result = subprocess.run([exe, *args], cwd=work, env=env, input=data,
                                capture_output=True, timeout=60, creationflags=subprocess.CREATE_NO_WINDOW)
        reject = reject or diagnostic is not None
        require(result.returncode == (1 if reject else 0),
                f"{args[0]} exited unexpectedly ({result.returncode})")
        if reject:
            require(not result.stdout and result.stderr and b"PRIVATE_MARKER" not in result.stderr
                    and (diagnostic is None or result.stderr.splitlines() == [diagnostic]),
                    f"Unexpected rejection output from {args[0]}")
        elif args[0] == "check-host":
            require(not result.stderr, "Invalid host check response")
        elif args[0] == "server-policy":
            require(not result.stderr, "Invalid offline server policy response")
        return result.stdout

    help_text = run("--help")
    server_probes = server_probe_supported(help_text)
    selective = selective_styles(help_text)
    display_help = [line.split() for line in help_text.splitlines()
                    if line.split()[:2] == [b"kestrel", b"displays"]]
    if display_help:
        require(len(display_help) == 1 and display_help[0][2:4] == [b"ROOT", b"[both|fps|keys|off]"],
                "Incomplete display selection help")
    check_host(run, help_text)
    check_reparent(run, work, help_text)
    run("init", ROOT)
    profile = work / ROOT / "manifest.json"
    if selective:
        default_keys = run("export-style", ROOT, "keys")
        selected_kss(default_keys, "keys")
    else:
        print("Selective style checks skipped. CLI help does not advertise selectors.")

    def check_empty_pipe(saved):
        before = profile.read_bytes()
        # input=b"" creates and closes a real stdin pipe without writing a byte.
        for data in (b"", b" \t\r\n", "\u2003".encode()):
            run("apply", ROOT, data=data, reject=True)
            require(profile.read_bytes() == before, "Empty input changed the profile manifest")
            require(run("show", ROOT) == saved, "Empty input changed the saved stylesheet")

    run("apply", ROOT, data=STYLE)
    run("create", ROOT, "Child", "1")
    run("select", ROOT, "2")
    require(run("show", ROOT) == STYLE, "Initial inheritance failed")
    run("set", ROOT, "fps", "color", "#123456")
    override = run("show", ROOT)
    require(b"#123456" in override, "Child override did not persist")
    check_empty_pipe(override)
    run("rename", ROOT, "1", "Practice EU")
    rows = [line.strip() for line in run("list", ROOT).splitlines()]
    require(rows == [b"1  Practice EU", b"* 2  Child (parent 1)"], "Rename changed links or selection")
    run("inherit-style", ROOT)
    require(run("show", ROOT) == STYLE, "Reset did not restore parent stylesheet")
    check_empty_pipe(STYLE)
    print("Passed EOF and whitespace rejection for both overridden and inherited styles")

    before = profile.read_bytes()
    exported = run("export-style", ROOT)
    preview = run("preview-style", data=exported)
    doc = json.loads(exported, object_pairs_hook=verify_dev.unique_object)
    require(doc == {"format": "kestrel.style.v1", "kss": preview.decode("utf-8")}
            and b"PRIVATE_MARKER" not in exported and b"#f1aa44" in preview.lower()
            and b"#keys" in preview and b"#fps" in preview, "Invalid style exchange")
    require(before == profile.read_bytes(), "Export or preview modified profiles")
    run("import-style", ROOT, "Snapshot", data=exported)
    require(run("show", ROOT) == STYLE, "Import replaced or selected a profile")
    if selective:
        before = profile.read_bytes()
        fps = run("export-style", ROOT, "fps")
        fps_kss = selected_kss(fps, "fps")
        require(b"#f1aa44" in fps_kss.lower()
                and run("preview-style", "fps", data=fps) == fps_kss
                and run("preview-style", "fps", data=exported) == fps_kss,
                "Invalid selective style exchange")
        require(profile.read_bytes() == before, "Selective export or preview modified profiles")
        run("import-style", ROOT, "FPS only", "fps", data=fps)
        require(run("show", ROOT) == STYLE, "Selective import changed selection")
    run("select", ROOT, "1")
    run("set", ROOT, "fps", "color", "#345678")
    changed = run("show", ROOT)
    run("select", ROOT, "2")
    require(b"#345678" in changed and run("show", ROOT) == changed, "Parent link is stale")
    run("select", ROOT, "3")
    require(run("show", ROOT) == preview and run("export-style", ROOT) == exported,
            "Imported profile did not retain its independent snapshot")
    if selective:
        run("select", ROOT, "4")
        require(run("export-style", ROOT, "fps") == fps
                and run("export-style", ROOT, "keys") == default_keys,
                "Selective import did not retain independent FPS and default keys")
        run("select", ROOT, "3")
        print("Passed selective FPS export, preview and independent import")

    before = profile.read_bytes()
    run("init", ROOT, reject=True)
    run("rename", ROOT, "3", "child", reject=True)
    run("import-style", ROOT, "SNAPSHOT", data=exported, reject=True)
    run("apply", ROOT, data=b"PRIVATE_MARKER {", reject=True)
    require(before == profile.read_bytes(), "Rejected operation overwrote profiles")
    print("Passed restart, inheritance reset, rename, preview, independent import and rejection checks")

    def probe_state():
        # A probe must close the display lease as well as preserve the profile.
        safety = profile.with_name("safety")
        return profile.read_bytes(), safety.read_bytes() if safety.exists() else None

    if server_probes:
        check_server_probes(run, work, probe_state)
    else:
        print("Server probe checks skipped. CLI help does not advertise --server.")

    def probe(output, guest=None):
        saved = probe_state()
        report = run("probe", ROOT, output.name)
        require(saved == probe_state(), "Probe changed profiles")
        if guest:
            labels = {b"FPS guest only", b"Keys guest only"}
            require({label for label in labels if label in report} == {guest},
                    "Unexpected guest selection")
        image = output.read_bytes()
        require(len(image) == 54 + 640 * 180 * 3 and image[:2] == b"BM"
                and struct.unpack_from("<iiHH", image, 18) == (640, 180, 1, 24)
                and image[54:] != image[54:57] * (640 * 180)
                and re.search(rb"^[1-9]\d* completed GPU (?:readbacks|draws)(?=\s|$)",
                              report, re.MULTILINE), "Invalid offscreen probe")
        return image

    def displays(mode, *, save=False):
        expected = [f"Displays: {mode}".encode()]
        if save:
            require(run("displays", ROOT, mode).splitlines() == expected, "Invalid display selection response")
        # Query in a fresh process to prove a write persisted after exit.
        require(run("displays", ROOT).splitlines() == expected, "Invalid display selection response")

    if display_help:
        displays("both")
        try:
            displays("off", save=True)
            saved = probe_state()
            run("probe", ROOT, "off.bmp", reject=True)
            require(not (work / "off.bmp").exists() and saved == probe_state(),
                    "Disabled probe created output or changed profiles")
            run("select", ROOT, "2")
            displays("both")
            run("select", ROOT, "3")
            displays("off")
            for mode, label in (("fps", b"FPS guest only"), ("keys", b"Keys guest only")):
                displays(mode, save=True)
                if gpu:
                    probe(work / f"{mode}.bmp", label)
        finally:
            run("select", ROOT, "3")
            displays("both", save=True)
        print("Passed display selection, restart, profile isolation and disabled probe")
        if gpu:
            print("Passed FPS-only and keys-only offscreen probes")
    else:
        print("Display selection checks skipped. CLI help does not advertise displays.")

    if gpu:
        before = profile.read_bytes()
        output = work / "probe.bmp"
        image = probe(output)
        run("probe", ROOT, output.name, reject=True)
        require(output.read_bytes() == image, "Existing probe was overwritten")
        require(before == profile.read_bytes() and run("show", ROOT) == preview,
                "Probe prevented clean profile restart")
        print(f"Passed offscreen probe and overwrite check. BMP SHA-256 {sha256(image).hexdigest()}")
    else:
        print("GPU probe skipped")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("zip", type=Path)
    parser.add_argument("--sha256", required=True, help="Trusted SHA-256 of the entire ZIP")
    parser.add_argument("--gpu", action="store_true", help="Also test the headless GPU probe")
    args = parser.parse_args()
    try:
        work = extract(args.zip, args.sha256)
        smoke(work, args.gpu)
    except (OSError, ValueError, BadZipFile, EOFError, RecursionError, NotImplementedError,
            struct.error, subprocess.TimeoutExpired) as error:
        parser.exit(1, f"CLI smoke check failed: {error}\n")


if __name__ == "__main__":
    main()
