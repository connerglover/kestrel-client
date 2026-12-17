"""Local read-only live review monitor. Python 3.10+ stdlib."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from collections import deque
import json
from report import ROLES, SURFACES, STATES, ROOT

PORT = 47891
HERE = Path(__file__).resolve().parent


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
                    entries.append({key: e[key] for key in
                                    ("role","surface","revision","state","note","time","score")})
                except (UnicodeError, TypeError, KeyError, ValueError):
                    continue
    return sorted(entries, key=lambda e:e["time"])


class Review(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.headers.get("Host") not in (f"127.0.0.1:{PORT}", f"localhost:{PORT}"):
            return self.send_error(403)
        if self.path == "/events":
            kind = "application/json"
            content = json.dumps(events(), allow_nan=False).encode()
        elif self.path == "/":
            kind = "text/html"
            content = (HERE / "index.html").read_bytes()
        elif self.path == "/manrope.ttf":
            kind = "font/ttf"
            content = (HERE.parents[1] / "prototypes" / "Manrope.ttf").read_bytes()
        else:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", kind + ("; charset=utf-8" if kind!="font/ttf" else ""))
        self.send_header("Content-Length", str(len(content)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Content-Security-Policy", "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; connect-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; font-src 'self'")
        self.end_headers()
        self.wfile.write(content)


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", PORT), Review) as server:
        server.serve_forever()
