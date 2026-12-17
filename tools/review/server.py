"""Loopback review monitor with one optional, pinned Studio launch. Python 3.10+ stdlib."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from collections import deque
import json
from urllib.parse import urlsplit
import hashlib
import os
import secrets
import subprocess
import threading
from report import ROLES, SURFACES, STATES, ROOT, MOODS, PLAN, ELEMENTS

import rubric
LEGACY_CAPS = {"basic": (4,5,1,0), "advanced": (3.5,2,3.5,1), "expert": (3,1,4,2)}
PORT = 47891
HERE = Path(__file__).resolve().parent


# A user action may open exactly the verified local proof. No request accepts
# arguments, paths, package IDs or commands. Other checkouts stay read-only.
DISTRIBUTION = HERE.parents[1] / "out/distribution"
PACKAGE = "Kestrel-Studio-0.1.0-dev.1-win64"
STUDIO = DISTRIBUTION / "20261216-211737-793" / PACKAGE
PREVIOUS_DATA = DISTRIBUTION / "20261216-195237-406" / PACKAGE / "data"
ARTIFACTS = {
    "kestrel-studio.exe": "80c93623e9e030f13e864be7a4be227bb01e5f8987d0574f89f6dfb97ceeffe9",
    "plugins/fps.wasm": "7f045fce07b6d1f87050f75f3ee40a7910fa6d1b0e859ada095543222f20f7ea",
    "plugins/keystrokes.wasm": "efac56f8de7cd35d63f5f7fd8324bae9ccf7689fc8eba3380dd76a39f33fba69",
}
TOKEN = secrets.token_urlsafe(32)
LOCK = threading.Lock()
studio_process = None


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
                except (UnicodeError, TypeError, KeyError, ValueError):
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


def snapshot():
    plan = json.loads(PLAN.read_text("utf-8"))
    base = HERE.parents[1] / "prototypes"
    stamps = {}
    for name in ("gui", "library", "settings", "play"):
        changed = [p.stat().st_mtime for p in (base / (name + ".js"), base / (name + ".css"))
                   if p.is_file() and not p.is_symlink()]
        if changed:
            stamps[name + ".js"] = max(changed)
    for source in ("apps/studio/src/paint.rs", "apps/studio/src/bitmap.rs",
                   "crates/scene/src/gpu.rs", "crates/scene/src/session.rs",
                   "crates/scene/src/pacing.rs"):
        path = HERE.parents[1] / source
        if path.is_file() and not path.is_symlink():
            stamps[path.name] = path.stat().st_mtime
    plan["changed"] = stamps
    plan["frames"] = {r: (ROOT / (r + ".jpg")).stat().st_mtime for r in ROLES
                      if (ROOT / (r + ".jpg")).is_file()}
    plan["native"] = ("open" if studio_process and studio_process.poll() is None
                      else "ready" if AVAILABLE else "unavailable")
    return plan


PREVIEWS = {name: kind for kind, files in {
    'text/html': ('stage.html', 'hud.html'),
    'text/css': ('gui.css', 'library.css', 'settings.css', 'play.css', 'editor.css'),
    'text/javascript': ('gui.js', 'library.js', 'settings.js', 'play.js', 'editor.js', 'styles.js'),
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
            path = HERE.parents[1] / "prototypes" / preview
            if not path.is_file() or path.is_symlink():
                return self.send_error(404)
            kind, content = PREVIEWS[preview], path.read_bytes()
        elif self.path == "/events":
            kind = "application/json"
            content = json.dumps(events(), allow_nan=False).encode()
        elif self.path == "/plan":
            kind = "application/json"
            content = json.dumps(snapshot()).encode()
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
            content = (HERE.parents[1] / "prototypes" / "Manrope.ttf").read_bytes()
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
