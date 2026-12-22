"""Build the local design preview. Run with --check to exercise the HUD offline."""

import argparse
import base64
import hashlib
import html
import json
from pathlib import Path
import re
import tempfile


ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "archive" / "prototypes"
OUTPUT = ROOT / "out" / "Kestrel-preview.html"
MIME = {".png": "image/png", ".svg": "image/svg+xml"}


def asset(name):
    path = SOURCE / name
    if not re.fullmatch(r"[a-zA-Z0-9._-]+", name) or path.resolve(strict=True) != path:
        raise ValueError(f"Expected a local prototype file: {name}")
    return path


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"Check preview integration at {old!r}")
    return text.replace(old, new)


def encoded(data):
    return base64.b64encode(data).decode("ascii")


def bundle():
    hashes = []
    images = {}

    def inline(script):
        if "</script" in script.lower():
            raise ValueError("Unexpected closing tag in script")
        digest = encoded(hashlib.sha256(script.encode()).digest())
        hashes.append(f"'sha256-{digest}'")
        return f"<script>{script}</script>"

    def document(name, hud=None):
        text = asset(name).read_text("utf-8")
        # srcdoc inherits the outer policy, including its child script hashes.
        text = re.sub(r'<meta http-equiv="Content-Security-Policy"[^>]*>', "", text, flags=re.I)

        def url(match):
            path = asset(match[1].strip(" \"'"))
            if path.suffix == ".ttf":
                return f'url("data:font/ttf;base64,{encoded(path.read_bytes())}")'
            index = images.setdefault(path, len(images))
            return f"var(--preview-image-{index})"

        def stylesheet(match):
            css = asset(match[1]).read_text("utf-8") if match[1] else match[2]
            if re.search(r"</style|@import", css, re.I):
                raise ValueError(f"Unsupported stylesheet in {name}")
            return "<style>" + re.sub(r"url\(([^)]+)\)", url, css) + "</style>"

        text = re.sub(r'<link rel="stylesheet" href="([^"]+)">|<style>(.*?)</style>',
                      stylesheet, text, flags=re.S)

        # Large data URLs exceed Chromium's CSS variable size limit. Use a
        # document-scoped blob for each image and share it with the editor.
        if hud is None:
            setup = "parent.applyPreviewImages(document)"
        else:
            payload = [[MIME[path.suffix], encoded(path.read_bytes())] for path in images]
            setup = """{
const urls = %s.map(([type, base64]) => {
  const raw = atob(base64), bytes = new Uint8Array(raw.length)
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i)
  return URL.createObjectURL(new Blob([bytes], {type}))
})
window.applyPreviewImages = doc => urls.forEach((url, i) =>
  doc.documentElement.style.setProperty('--preview-image-' + i, 'url(' + url + ')'))
window.applyPreviewImages(document)
}""" % json.dumps(payload)

        # All entry scripts are classic deferred scripts or at the end of body.
        scripts = [inline(setup)]

        def collect(match):
            file = match[1]
            script = asset(file).read_text("utf-8")
            if file == "editor.js":
                # about:srcdoc has neither the original fragment nor the parent
                # URL. Keep both postMessage source and origin checks intact.
                script = replace_once(script, "location.hash==='#walkthrough'",
                                      "window.frameElement?.dataset.route==='#walkthrough'")
                script = replace_once(script, "location.protocol==='file:'?'*':location.origin",
                                      "window.origin==='null'?'*':window.origin")
            if file == "gui.js" and hud is not None:
                # The HTML attribute lives inside a JavaScript string.
                value = json.dumps(html.escape(hud, quote=True), ensure_ascii=False)[1:-1]
                script = replace_once(script, 'src="hud.html#walkthrough"',
                                      f'data-route="#walkthrough" srcdoc="{value}"')
            scripts.append(inline(script))
            return ""

        text = re.sub(r'<script(?: defer)? src="([^"]+)"></script>', collect, text)
        if re.search(r"<(?:script|link)\b", text, re.I) or len(scripts) == 1:
            raise ValueError(f"Unexpected script or link markup in {name}")
        return replace_once(text, "</body>", "\n".join(scripts) + "</body>")

    text = document("workspace.html", document("hud.html"))
    policy = ("default-src 'none'; base-uri 'none'; form-action 'none'; "
              "style-src 'unsafe-inline'; img-src blob: data:; font-src data:; script-src " + " ".join(hashes))
    text = replace_once(text, '<meta charset="utf-8">',
                        f'<meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="{policy}">')
    text = re.sub(r"<title>.*?</title>", "<title>Kestrel · Offline design preview</title>", text)
    license_text = asset("OFL.txt").read_text("utf-8")
    license_tag = f'<template id="manrope-license">{html.escape(license_text)}</template>'
    return replace_once(text, "</head>", license_tag + "</head>")


def check(path):
    from playwright.sync_api import expect, sync_playwright

    # Serve the HTTP case entirely in memory. No listener or network access.
    url = "http://preview.invalid/Kestrel-preview.html"
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chromium", headless=True)
        for entry in [path.as_uri(), url]:
            page = browser.new_page(offline=True, reduced_motion="reduce")
            failures = []
            page.on("pageerror", lambda e: failures.append(str(e)))
            page.on("console", lambda m: failures.append(m.text) if m.type == "error" else None)

            def record(request):
                if request.url != entry and not request.url.startswith(("data:", "blob:")):
                    failures.append(request.url[:100])

            def offline(route):
                if entry == url == route.request.url and route.request.is_navigation_request():
                    return route.fulfill(path=path, content_type="text/html; charset=utf-8")
                route.abort()

            page.on("request", record)
            page.route("http*://**/*", offline)
            page.set_default_timeout(5000)
            try:
                page.goto(entry)
                expect(page.locator(".ws-hero")).to_have_css("background-image", re.compile(r'url\("blob:'))
                page.evaluate("""async () => {
                    if (!(await document.fonts.load('14px Manrope')).length) throw Error('Missing font')
                    const style = document.documentElement.style
                    const images = [...style].filter(key => key.startsWith('--preview-image-'))
                    if (images.length < 2) throw Error('Missing background images')
                    for (const key of images) {
                        const img = new Image()
                        img.src = style.getPropertyValue(key).match(/blob:[^")]+/)[0]
                        await img.decode()
                    }
                }""")
                page.locator("#ws-nav").get_by_role("button", name="Profiles", exact=True).click()
                edit = page.get_by_role("button", name="Edit HUD", exact=True)
                edit.click()
                editor = page.frame_locator("#kh-frame")
                editor.locator("#themes").click()
                expect(editor.locator("body")).to_have_css("background-image", re.compile(r'url\("blob:'))
                editor.get_by_role("button", name="Apply Glacier").click()
                editor.locator("#done").click()
                expect(edit).to_be_visible()
                edit.click()
                expect(editor.locator("#fps")).to_have_css("color", "rgb(183, 255, 255)")
                editor.locator("#done").click()
                expect(edit).to_be_visible()
            finally:
                page.close()
                if failures:
                    raise RuntimeError(failures)
            print(entry.split(":")[0], "HUD round trip passed")
        browser.close()


def serve(data):
    """Expose just this design preview on loopback, never the checkout or profiles."""
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

    class Preview(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            if self.headers.get("Host") not in ("127.0.0.1:47893", "localhost:47893"):
                return self.send_error(403)
            if self.path not in ("/", "/Kestrel-preview.html"):
                return self.send_error(404)
            # New builds are published atomically. Do not serve arbitrary files
            # from out/ or an export which differs from the reviewed sources.
            current = data
            try:
                if OUTPUT.resolve(strict=True) == OUTPUT and OUTPUT.stat().st_size <= 16_777_216:
                    candidate = OUTPUT.read_bytes()
                    if candidate != data and candidate == bundle().encode():
                        current = candidate
            except (OSError, ValueError):
                pass
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Security-Policy", "frame-ancestors 'none'")
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Content-Length", str(len(current)))
            self.end_headers()
            self.wfile.write(current)

    with ThreadingHTTPServer(("127.0.0.1", 47893), Preview) as server:
        server.serve_forever()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--serve", action="store_true", help="Serve the local draft on loopback port 47893")
    args = parser.parse_args()
    data = bundle().encode()
    OUTPUT.parent.mkdir(exist_ok=True)
    if OUTPUT.parent.resolve() != OUTPUT.parent:
        raise ValueError("Redirected output directory")
    with tempfile.NamedTemporaryFile(dir=OUTPUT.parent, suffix=".html", delete=False) as file:
        temp = Path(file.name)
        file.write(data)
    try:
        if args.check:
            check(temp)
            if bundle().encode() != data:
                raise RuntimeError("Preview inputs changed during checks. Rebuild from the latest files.")
        temp.replace(OUTPUT)
    finally:
        temp.unlink(missing_ok=True)
    print(OUTPUT, len(data), "bytes", hashlib.sha256(data).hexdigest())
    if args.serve:
        serve(data)


if __name__ == "__main__":
    main()
