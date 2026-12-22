"""Loopback review monitor with one optional, pinned Studio launch. Python 3.10+ stdlib."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from collections import deque
from datetime import datetime
import json
from urllib.parse import urlsplit
import hashlib
import os
import re
import secrets
import stat
import subprocess
import threading
import time
from report import ROLES, SURFACES, STATES, ROOT, MOODS, PLAN, ELEMENTS

import rubric
import retest
LEGACY_CAPS = {"basic": (4,5,1,0), "advanced": (3.5,2,3.5,1), "expert": (3,1,4,2)}
PORT = 47891
HERE = Path(__file__).resolve().parent
OUTPUT = HERE.parents[1] / "out"


# A user action may open exactly the verified local proof. No request accepts
# arguments, paths, package IDs or commands. Other checkouts stay read-only.
DISTRIBUTION = OUTPUT / "distribution"
PACKAGE = "Kestrel-Studio-0.1.0-dev.1-win64"
STUDIO = DISTRIBUTION / "20261217-131052-809" / PACKAGE
PREVIOUS_DATA = DISTRIBUTION / "20261216-195237-406" / PACKAGE / "data"
ARTIFACTS = {
    "kestrel-studio.exe": "a8527047c82db030345f164240d871c2f340525c96987250720921abd8740cff",
    "kestrel.exe": "92591f550acd29f9616ee2f6f49ec641d5f73c594fb64de915389b5ff2e1626b",
    "plugins/fps.wasm": "7f045fce07b6d1f87050f75f3ee40a7910fa6d1b0e859ada095543222f20f7ea",
    "plugins/keystrokes.wasm": "efac56f8de7cd35d63f5f7fd8324bae9ccf7689fc8eba3380dd76a39f33fba69",
}
STUDIO_FRAMES = {
    "/studio/daylight-potato.png": "5d684a5c3b9575a3136db37cac1960441ed5931e6274f02b7e1496be1f7c318f",
    "/studio/daylight-competitive.png": "45d27521cd8043b6e57a94d5fa427e31801b8e3b94a8fbcbc6c5c21e7e5116a4",
    "/studio/daylight-balanced.png": "93f1489c0f1d27bcdad04948e49976751ea08828edcd753109c4d1dd4e0ff9f2",
    "/studio/daylight-cinematic.png": "7c411ec7ee5d44ebe9366f1d73115024532175653c2c7fccc790417b0bfa7c88",
    "/studio/first.png": "468a8752510da150abd536dc30e2af06d101100d6bbed96b0bdf01d6554b2827",
    "/studio/compact.png": "6ba9fb2733fcc658d2e731dd3c79e6e503695352eac11e56276b9dd5c4084c04",
    "/studio/no-plugins.png": "89281f91f41dd6b89e7280aa8db960575c5c1fe86ca363768102b7967b642d0d",
    "/studio/keys-only.png": "de73ab778e83b24f0e0568f40ffd653e5b245c2a76a3599754b04ee691dd824c",
    "/studio/selected-fps.png": "fae1e5af710c9432ddfd0ee9a3bdb8f9e7fecad8eeea49eff7a77c31c0e51f9b",
}
GALLERY_IDS = ("overview", "detail", "wide")
GALLERY_METRICS = ("draws", "triangles", "culled", "resident_bytes")
GALLERY_MANIFEST_BYTES = 4_096
PNG_BYTES = 8 * 1024 * 1024
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
GALLERY_CHECK_TTL = 10
AGENT_TTL = 90
TOKEN = secrets.token_urlsafe(32)
LOCK = threading.Lock()
studio_process = None
GALLERY_LOCK = threading.Lock()
gallery_checks = {}


def verified():
    try:
        return os.name == "nt" and STUDIO.resolve(strict=True) == STUDIO and all(
            (STUDIO / name).resolve(strict=True) == STUDIO / name
            and hashlib.sha256((STUDIO / name).read_bytes()).hexdigest() == expected
            for name, expected in ARTIFACTS.items())
    except OSError:
        return False


AVAILABLE = verified()


def studio_command():
    # Reuse the preceding portable install without reading or migrating profiles.
    args = [str(STUDIO / "kestrel-studio.exe")]
    if PREVIOUS_DATA.is_dir():
        if PREVIOUS_DATA.resolve(strict=True) != PREVIOUS_DATA:
            raise OSError("Redirected Studio data directory")
        args.extend(["--data", str(PREVIOUS_DATA)])
    return args


def events():
    entries = []
    for role in ROLES:
        path = ROOT / (role + ".jsonl")
        if path.is_symlink() or not path.is_file():
            continue
        with path.open("rb") as f:
            f.seek(max(0, path.stat().st_size - 512 * 1024))
            for line in deque(f, 500):
                try:
                    e = json.loads(line)
                    if (e["role"] != role or e["surface"] not in SURFACES or
                        e["state"] not in STATES or type(e["revision"]) is not int or
                        type(e["note"]) is not str or len(e["note"]) > 540 or
                        type(e["time"]) is not str or
                        (e["score"] is not None and not 0 <= e["score"] <= 10)):
                        continue
                    item = {key: e[key] for key in
                                    ("role","surface","revision","state","note","time","score")}
                    if e.get("rubric") in (2, 3, 4):
                        stress = e.get("stress")
                        if e["rubric"] >= 3 and e["state"] == "final" and (
                                not isinstance(stress, str) or not 20 <= len(stress.strip()) <= 400):
                            continue
                        ratings = e.get("ratings")
                        reasons = e.get("reasons")
                        if e["state"] in ("estimate","final"):
                            if e["rubric"] == 4:
                                visual = e.get("visual")
                                if rubric.compose(visual, ratings[1:]) != ratings:
                                    continue
                                item["visual"] = visual
                            if rubric.score(role, ratings) != e["score"]:
                                continue
                        elif ratings is not None or e["score"] is not None:
                            continue
                        if e["state"] == "final" and (not isinstance(reasons,list)
                                or len(reasons) != len(rubric.CRITERIA)
                                or any(not isinstance(x,str) or not 1 <= len(x.strip()) <= 200 for x in reasons)):
                            continue
                        item.update(rubric=e["rubric"], ratings=ratings, reasons=reasons, stress=stress)
                        if "comparison" in e:
                            ref = e["comparison"]
                            client = ref["client"]
                            if (client not in rubric.ESTIMATES[role] or
                                    ref["score"] != rubric.score(role, rubric.ESTIMATES[role][client])):
                                continue
                            item["comparison"] = dict(client=client, score=ref["score"],
                                                      note=retest.text(ref["note"], 400))
                        if "retest" in e:
                            audit = e["retest"]
                            ctx = retest.context(ROOT, PLAN, role, e["surface"], e.get("element"),
                                                 e["revision"], item.get("comparison", {}).get("client"))
                            changes = [(v["change"], k, v["after"], v["reason"])
                                       for k, v in audit["updates"].items()]
                            facets, other, reasons, expected = retest.apply(
                                ctx, audit["base"], audit["tests"].items(), changes,
                                audit["prior"], e["state"] == "final")
                            if (expected != audit or reasons != item["reasons"] or
                                    facets != item["visual"] or other != ratings[1:]):
                                continue
                            item["retest"] = expected
                        if "comparison" in e and ("field" in ref or "match" in ref):
                            scope = ({k: ctx["changes"][k] for k in audit["tests"]}
                                     if "retest" in e else None)
                            comparison = retest.benchmark(role, client, ref["field"], ref["match"],
                                                          ref["note"], scope)
                            if ref != comparison:
                                continue
                            item["comparison"] = comparison
                    points = e.get("points")
                    if points is not None:
                        caps = LEGACY_CAPS[role]
                        if (len(points) != 4 or any(not 0 <= p <= cap for p, cap in zip(points,caps))
                                or e["score"] != round(sum(points), 3)):
                            continue
                        item["points"] = points
                    if e.get("element") in ELEMENTS:
                        item["element"] = e["element"]
                    if e.get("reaction") in MOODS:
                        item["reaction"] = e["reaction"]
                    if e.get("design") in ("clear", "revise"):
                        item["design"] = e["design"]
                    entries.append(item)
                except (UnicodeError, TypeError, KeyError, ValueError, AttributeError, OSError):
                    continue
    # A follow-up comment describes an interaction. It must not replace a
    # verdict, add an active reviewer or affect the numeric gate.
    results, latest = [], {}
    for event in sorted(entries, key=lambda e:e["time"]):
        key = (event["role"], event["surface"], event.get("element"), event["revision"])
        if event["state"] == "moment":
            if key in latest and event.get("reaction"):
                latest[key].setdefault("moments", []).append(
                    dict(time=event["time"], reaction=event["reaction"], note=event["note"]))
            continue
        latest[key] = event
        results.append(event)
    return results


SOURCE_LOCK = threading.Lock()
SOURCE_TTL = 10
SOURCE_ENTRIES = 4096
SOURCE_BYTES = 32 * 1024 * 1024
SOURCE_FILE_BYTES = 2 * 1024 * 1024
SOURCE_STAMPS = {"archive/apps/studio/src/paint.rs", "archive/apps/studio/src/bitmap.rs",
                 "archive/apps/studio/src/signals.rs", "crates/store/src/backup.rs",
                 "crates/runtime/src/bin/profile/transfer.rs", "crates/runtime/tests/profile_transfer.rs",
                 "crates/scene/src/gpu.rs", "crates/scene/src/session.rs",
                 "crates/scene/src/pacing.rs"}
source_cache = None


def local_entry(path):
    info = path.lstat()
    # Python 3.10 has no Path.is_junction(). Reject all Windows reparse points.
    if (stat.S_ISLNK(info.st_mode)
            or getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
        raise OSError("Redirected local path")
    if stat.S_ISREG(info.st_mode) and info.st_nlink != 1:
        raise OSError("Linked local file")
    return info


def artifact_info(path, limit):
    parts = path.relative_to(OUTPUT).parts
    if not parts or ".." in parts:
        raise OSError("Invalid output path")
    folder = OUTPUT
    for part in parts:
        if not stat.S_ISDIR(local_entry(folder).st_mode):
            raise OSError("Expected output directory")
        folder /= part
    info = local_entry(path)
    if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= limit:
        raise OSError("Invalid output file")
    return info


def artifact_stamp(info):
    return (info.st_dev, info.st_ino, info.st_nlink, info.st_mode, info.st_size,
            info.st_mtime_ns, info.st_ctime_ns)


def read_artifact(path, limit):
    info = artifact_info(path, limit)
    stamp = artifact_stamp(info)
    flags = (os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0)
             | getattr(os, "O_NONBLOCK", 0))
    with os.fdopen(os.open(path, flags), "rb") as file:
        opened = artifact_stamp(os.fstat(file.fileno()))
        # On Windows, pathname and handle stat can report different ctime values.
        if (opened[:-1] != stamp[:-1]
                or artifact_stamp(artifact_info(path, limit)) != stamp):
            raise OSError("Output file changed while opening")
        data = file.read(info.st_size + 1)
        if (len(data) != info.st_size or artifact_stamp(os.fstat(file.fileno())) != opened
                or artifact_stamp(artifact_info(path, limit)) != stamp):
            raise OSError("Output file changed while reading")
    return data


def read_png(path, digest):
    data = read_artifact(path, PNG_BYTES)
    if not data.startswith(PNG_SIGNATURE) or hashlib.sha256(data).hexdigest() != digest:
        raise OSError("Output image failed verification")
    return data


def unique_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("Duplicate JSON key")
    return result


def agent_snapshot():
    """Lead publishes only confirmed running names and public tasks, never a transcript.

    Atomically replace out/agents.json after checking the roster. Use Unix seconds
    for observed and a running object such as {"transport": "Check interrupted writes"}.
    An unavailable observation is different from a confirmed empty roster.
    """
    try:
        raw = read_artifact(OUTPUT / "agents.json", 16_384)
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object)
        if type(data) is not dict or data.keys() != {"observed", "running"}:
            return None
        observed, running = data["observed"], data["running"]
        now = time.time()
        if (type(observed) not in (int, float) or not now - AGENT_TTL < observed <= now
                or type(running) is not dict or len(running) > 20):
            return None
        for name, task in running.items():
            if (not re.fullmatch(r"[a-z][a-z0-9_-]{0,39}", name) or name in ("lead", "root")
                    or type(task) is not str or not 1 <= len(task) <= 180
                    or not task.isprintable() or task != task.strip()):
                return None
        return data
    except (OSError, ValueError, RecursionError):
        return None


def gallery_manifest():
    try:
        data = read_artifact(OUTPUT / "gallery/current.json", GALLERY_MANIFEST_BYTES)
        gallery = json.loads(data.decode("utf-8"), object_pairs_hook=unique_object)
        if type(gallery) is not dict or gallery.keys() != {"revision", "captured", "adapter", "frames"}:
            return None
        revision, captured, adapter, frames = (gallery[key] for key in ("revision", "captured", "adapter", "frames"))
        if (type(revision) is not str or not re.fullmatch(r"[a-f0-9]{7,40}", revision)
                or type(captured) is not str or not re.fullmatch(
                    r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]{1,9})?(?:Z|\+00:00)",
                    captured)
                or type(adapter) is not str or not 1 <= len(adapter) <= 160
                or not adapter.isprintable() or adapter != adapter.strip()
                or type(frames) is not list or not 1 <= len(frames) <= len(GALLERY_IDS)):
            return None
        datetime.fromisoformat(captured[:19])
        ids = set()
        for frame in frames:
            if (type(frame) is not dict or frame.keys() != {"id", "sha256", *GALLERY_METRICS}
                    or frame["id"] not in GALLERY_IDS or frame["id"] in ids
                    or type(frame["sha256"]) is not str or not re.fullmatch(r"[a-f0-9]{64}", frame["sha256"])
                    or any(type(frame[key]) is not int or not 0 <= frame[key] < 2**53
                           for key in GALLERY_METRICS)):
                return None
            ids.add(frame["id"])
        return gallery
    except (OSError, ValueError, RecursionError):
        return None


def gallery_snapshot():
    global gallery_checks
    gallery = gallery_manifest()
    if gallery is None:
        return None
    with GALLERY_LOCK:
        checks = {}
        now = time.monotonic()
        try:
            for frame in gallery["frames"]:
                digest = frame["sha256"]
                path = OUTPUT / "gallery" / (digest + ".png")
                stamp = artifact_stamp(artifact_info(path, PNG_BYTES))
                saved_stamp, expires = checks.get(path, gallery_checks.get(path, (None, 0)))
                if stamp != saved_stamp or now >= expires:
                    read_png(path, digest)
                    expires = now + GALLERY_CHECK_TTL
                checks[path] = (stamp, expires)
        except OSError:
            gallery_checks = {}
            return None
        gallery_checks = checks
    return gallery


def gallery_image(url):
    route = re.fullmatch(r"/gallery/(overview|detail|wide)\.png\?v=([a-f0-9]{64})", url)
    if route is None:
        raise OSError("Invalid gallery route")
    frame_id, digest = route.groups()
    gallery = gallery_manifest()
    if gallery is None or not any(
            frame["id"] == frame_id and frame["sha256"] == digest for frame in gallery["frames"]):
        raise OSError("Gallery image is unavailable")
    return read_png(OUTPUT / "gallery" / (digest + ".png"), digest)


def source_files(root, totals):
    """Mirror Cargo.toml's members, archive included, plus standalone plugins."""
    remaining = SOURCE_ENTRIES
    pending = [root / folder for folder in
               ("apps", "crates", "archive/apps", "archive/crates", "plugins")]
    while pending:
        folder = pending.pop()
        parts = folder.relative_to(root).parts
        parts = parts[1:] if parts[0] == "archive" else parts
        try:
            if not stat.S_ISDIR(local_entry(folder).st_mode):
                raise OSError("Expected source directory")
            if len(parts) == 2:
                if not stat.S_ISREG(local_entry(folder / "Cargo.toml").st_mode):
                    raise OSError("Expected member manifest")
                totals["packages"] += 1
            with os.scandir(folder) as entries:
                for entry in entries:
                    if not remaining:
                        totals["complete"] = False
                        return
                    remaining -= 1
                    name = entry.name
                    if name.lower() in ("out", "target") or name.startswith("."):
                        continue
                    if not re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9_.-]*", name):
                        totals["complete"] = False
                        continue
                    path = folder / name
                    try:
                        info = local_entry(path)
                    except OSError:
                        totals["complete"] = False
                        continue
                    if stat.S_ISDIR(info.st_mode):
                        if parts[0] == "plugins":
                            continue
                        if len(parts) == 2 and name not in ("src", "tests", "examples", "benches"):
                            continue
                        if len(parts) >= 16:
                            totals["complete"] = False
                        else:
                            pending.append(path)
                        continue
                    if len(parts) == 1 and parts[0] != "plugins":
                        continue
                    if len(parts) == 2 and name != "build.rs":
                        continue
                    if path.suffix in (".rs", ".wgsl") and stat.S_ISREG(info.st_mode):
                        yield path, info
        except OSError:
            totals["complete"] = False


def scan_source(root):
    totals = dict(files=0, lines=0, rust=0, shaders=0, packages=0, latest=0, recent=[], complete=True)
    stamps = {}
    budget = SOURCE_BYTES
    for path, info in source_files(root, totals):
        if info.st_size > min(SOURCE_FILE_BYTES, budget):
            totals["complete"] = False
            continue
        budget -= info.st_size
        try:
            with path.open("rb") as f:
                data = f.read(info.st_size + 1)
            if len(data) != info.st_size:
                totals["complete"] = False
                continue
            count = sum(bool(line.strip()) for line in data.decode("utf-8-sig").splitlines())
        except (OSError, UnicodeError):
            totals["complete"] = False
            continue
        totals["files"] += 1
        totals["rust" if path.suffix == ".rs" else "shaders"] += count
        relative = path.relative_to(root).as_posix()
        totals["recent"].append(dict(path=relative, time=info.st_mtime))
        if (relative in SOURCE_STAMPS or relative.startswith("crates/scene/src/")
                or relative in {"archive/apps/studio/examples/gallery.rs", "archive/apps/studio/src/capture.rs"}):
            stamps[path.name] = info.st_mtime
    totals["lines"] = totals["rust"] + totals["shaders"]
    totals["recent"] = sorted(totals["recent"], key=lambda x: (-x["time"], x["path"]))[:5]
    if totals["recent"]:
        totals["latest"] = totals["recent"][0]["time"]
    return totals, stamps


def source_inventory():
    global source_cache
    with SOURCE_LOCK:
        if source_cache is None or time.monotonic() >= source_cache[0]:
            result = scan_source(HERE.parents[1])
            source_cache = (time.monotonic() + SOURCE_TTL, result)
        return source_cache[1]


def latest_repeats(client):
    """Only a local success for the exact catalog group can add Kestrel checks."""
    directory = OUTPUT / "harness-status"
    try:
        if not stat.S_ISDIR(local_entry(directory).st_mode) or directory.resolve() != directory:
            return
        names = set(os.listdir(directory))
    except OSError:
        return
    for suite in ("pvp", "client", "world", "render"):
        if not any(name.startswith(suite + "-") for name in names):
            continue
        try:
            groups = json.loads((HERE.parent / "parity" / (suite + ".json")).read_text("utf-8"))
        except (ValueError, OSError):
            continue
        for group in groups:
            key = group["id"]
            if key + ".json" not in names or not re.fullmatch(r"[a-z][a-z0-9-]+", key):
                continue
            path = directory / (key + ".json")
            try:
                receipt = json.loads(read_artifact(path, 512), object_pairs_hook=unique_object)
                spec = json.dumps(group, sort_keys=True, separators=(",", ":"), allow_nan=False)
                if (not isinstance(receipt, dict) or set(receipt) != {"spec", "observer"}
                        or receipt["spec"] != hashlib.sha256(spec.encode()).hexdigest()
                        or not isinstance(receipt["observer"], str)
                        or not re.fullmatch("[0-9a-f]{64}", receipt["observer"])):
                    continue
                when = local_entry(path).st_mtime
            except (OSError, ValueError, RecursionError):
                continue
            item = client["observations"].setdefault(key, {})
            item.update(cases=[row[0] for row in group["cases"]], checked=when,
                        observer=receipt["observer"][:12])
            item.setdefault("note", "Two complete Kestrel runs agreed on the same inputs. No game comparison.")


def snapshot():
    plan = json.loads(PLAN.read_text("utf-8"))
    plan["workspace"] = True
    agents = agent_snapshot()
    plan["agentsObserved"] = agents["observed"] if agents else None
    plan["activeAgents"] = list(agents["running"]) if agents else []
    if agents:
        plan["team"].extend([name, "", task] for name, task in agents["running"].items())
    plan["client"] = json.loads((HERE / "client.json").read_text("utf-8"))
    latest_repeats(plan["client"])
    plan["client"]["updated"] = (HERE / "client.json").stat().st_mtime
    for name in ("index.html", "server.py", "client.json", "test_connected.py"):
        plan.setdefault("changed", {})[name] = (HERE / name).stat().st_mtime
    base = HERE.parents[1] / "archive" / "prototypes"
    stamps = plan["changed"]
    for name in ("gui", "library", "settings", "play", "workspace", "spaces", "personalize", "commands"):
        changed = [p.stat().st_mtime for p in (base / (name + ".js"), base / (name + ".css"))
                   if p.is_file() and not p.is_symlink()]
        if changed:
            stamps[name + ".js"] = max(changed)
    plan["source"], native_stamps = source_inventory()
    stamps.update(native_stamps)
    plan["changed"] = stamps
    plan["frames"] = {r: (ROOT / (r + ".jpg")).stat().st_mtime for r in ROLES
                      if (ROOT / (r + ".jpg")).is_file()}
    plan["gallery"] = gallery_snapshot()
    plan["native"] = ("open" if studio_process and studio_process.poll() is None
                      else "ready" if AVAILABLE else "unavailable")
    return plan


PREVIEWS = {name: kind for kind, files in {
    'text/html': ('stage.html', 'hud.html', 'workspace.html'),
    'text/css': ('gui.css', 'library.css', 'settings.css', 'play.css', 'editor.css',
                 'workspace.css', 'commands.css', 'personalize.css', 'spaces.css'),
    'text/javascript': ('gui.js', 'library.js', 'settings.js', 'play.js', 'editor.js', 'styles.js',
                        'workspace.js', 'commands.js', 'personalize.js', 'spaces.js'),
    'image/svg+xml': ('alpenglow.svg',),
    'image/png': ('valley.png',), 'font/ttf': ('Manrope.ttf',)
}.items() for name in files}


class Review(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        global studio_process
        host = self.headers.get("Host")
        if (self.path != "/open-studio" or host not in (f"127.0.0.1:{PORT}", f"localhost:{PORT}")
                or self.headers.get("Origin") != "http://" + host
                or self.headers.get("Sec-Fetch-Site") != "same-origin"
                or self.headers.get("Content-Length", "0") != "0"
                or not secrets.compare_digest(self.headers.get("X-Kestrel", ""), TOKEN)):
            return self.send_error(403)
        with LOCK:
            if studio_process and studio_process.poll() is None:
                return self.send_error(409)
            if not verified():
                return self.send_error(412)
            try:
                studio_process = subprocess.Popen(studio_command(),
                    cwd=STUDIO, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL, creationflags=subprocess.CREATE_NO_WINDOW)
            except OSError:
                return self.send_error(503)
        self.send_response(204)
        self.end_headers()

    def do_GET(self):
        if self.headers.get("Host") not in (f"127.0.0.1:{PORT}", f"localhost:{PORT}"):
            return self.send_error(403)
        if self.path == "/favicon.ico":
            self.send_response(204)
            self.end_headers()
            return
        preview = urlsplit(self.path).path.removeprefix("/demo/")
        if self.path.startswith("/demo/") and preview in PREVIEWS:
            path = HERE.parents[1] / "archive" / "prototypes" / preview
            if not path.is_file() or path.is_symlink():
                return self.send_error(404)
            kind, content = PREVIEWS[preview], path.read_bytes()
        elif self.path == "/parity":
            # Only curated specifications. Never serve captures or run an adapter.
            root = HERE.parent / "parity"
            try:
                suites = {}
                for name in ("pvp", "client", "world", "render"):
                    src = root / (name + ".json")
                    if src.resolve(strict=True) != src or local_entry(src).st_size > 1_048_576:
                        return self.send_error(404)
                    suites[name] = json.loads(src.read_text("utf-8"))
                kind, content = "application/json", json.dumps(suites, allow_nan=False).encode()
            except (ValueError, OSError):
                return self.send_error(503)
        elif self.path == "/events":
            kind = "application/json"
            content = json.dumps(events(), allow_nan=False).encode()
        elif self.path == "/plan":
            kind = "application/json"
            content = json.dumps(snapshot()).encode()
        elif self.path.startswith("/gallery/") or self.path in STUDIO_FRAMES:
            try:
                if self.path in STUDIO_FRAMES:
                    path = STUDIO.parent / "smoke test" / self.path.removeprefix("/studio/")
                    content = read_png(path, STUDIO_FRAMES[self.path])
                else:
                    content = gallery_image(self.path)
                kind = "image/png"
            except OSError:
                return self.send_error(404)
        elif self.path.split("?")[0] in ["/frame/" + role for role in ROLES]:
            frame = ROOT / (self.path.split("?")[0].split("/")[-1] + ".jpg")
            if frame.is_symlink() or not frame.is_file() or frame.stat().st_size > 1500000:
                return self.send_error(404)
            kind = "image/jpeg"
            content = frame.read_bytes()
        elif self.path == "/rubric":
            kind = "application/json"
            content = json.dumps(dict(**rubric.public(),legacy=LEGACY_CAPS)).encode()
        elif self.path == "/":
            kind = "text/html"
            content = (HERE / "index.html").read_bytes().replace(b"__SESSION__", TOKEN.encode("ascii"))
        elif self.path == "/manrope.ttf":
            kind = "font/ttf"
            content = (HERE.parents[1] / "archive" / "prototypes" / "Manrope.ttf").read_bytes()
        else:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", kind + ("; charset=utf-8" if kind.startswith(("text/", "application/")) else ""))
        self.send_header("Content-Length", str(len(content)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Referrer-Policy", "no-referrer")
        if self.path.startswith("/demo/"):
            self.send_header("Content-Security-Policy", "default-src 'none'; base-uri 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; frame-src 'self'; frame-ancestors 'self'; img-src 'self' data:; font-src 'self'; form-action 'none'")
        else:
            self.send_header("Content-Security-Policy", "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; connect-src 'self'; img-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; font-src 'self'")
        self.end_headers()
        self.wfile.write(content)


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", PORT), Review) as server:
        server.serve_forever()
