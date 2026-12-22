"""Isolated loopback smoke test. Never opens a desktop window."""
from base64 import b64decode
from hashlib import sha256
import json
import os
import stat
import subprocess
import threading
import time
import unittest
from unittest.mock import patch
from urllib.request import Request, urlopen
from urllib.error import HTTPError
from http.server import ThreadingHTTPServer

import server
import rubric
import report
import retest
from pathlib import Path
from tempfile import TemporaryDirectory


PNG = b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLbtAAAAABJRU5ErkJggg==")
DIGEST = sha256(PNG).hexdigest()


def manifest(digest=DIGEST):
    return dict(revision="ab01cd2", captured="2026-12-16T08:09:10.123456Z", adapter="Local adapter (Vulkan)",
                frames=[dict(id="overview", draws=4, triangles=48, culled=2, resident_bytes=128, sha256=digest)])


class Watcher(unittest.TestCase):
    def test_agent_snapshot(self):
        with TemporaryDirectory() as tmp, patch.object(server, "OUTPUT", Path(tmp).resolve()), \
                patch.object(server.time, "time", return_value=1000):
            path = server.OUTPUT / "agents.json"
            self.assertIsNone(server.agent_snapshot())
            tasks = {f"worker_{i}": "Checking terrain" for i in range(20)}
            data = dict(observed=910.5, running=tasks)
            path.write_text(json.dumps(data))
            plan = server.snapshot()
            self.assertEqual(plan["agentsObserved"], 910.5)
            self.assertEqual(plan["activeAgents"], list(tasks))
            self.assertIn(["worker_0", "", "Checking terrain"], plan["team"])
            self.assertEqual(plan["team"][0][0], "Lead")
            for bad in (
                "{", "x"*16385, '{"observed":1000,"running":{"a":"one","a":"two"}}',
                json.dumps(dict(data, unexpected="private")),
                *(json.dumps(dict(data, observed=t)) for t in (910, 1001, True, None, "1000", float("nan"))),
                *(json.dumps(dict(data, running=r)) for r in (
                    [], dict(tasks, extra="21st task"), {"root": "Task"}, {"lead": "Task"},
                    {"../bad": "Task"}, {"a": ""}, {"a": "task\nnext"}, {"a": "x"*181}, {"a": {}})),
            ):
                with self.subTest(raw=bad[:80]):
                    path.write_text(bad)
                    self.assertIsNone(server.agent_snapshot())
            path.write_text(json.dumps(dict(observed=1000, running={})))
            self.assertEqual(server.agent_snapshot(), {"observed": 1000, "running": {}})

    def test_repeat_receipt_matches_exact_group_only(self):
        group = json.loads((server.HERE.parent / "parity/render.json").read_text("utf-8"))[0]
        digest = sha256(json.dumps(group, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
        with TemporaryDirectory() as tmp, patch.object(server, "OUTPUT", Path(tmp).resolve()):
            folder = server.OUTPUT / "harness-status"
            folder.mkdir()
            path = folder / (group["id"] + ".json")
            def load():
                client = {"observations": {}}
                server.latest_repeats(client)
                return client["observations"]
            for data in ["{", "x"*513, json.dumps(dict(spec="0"*64, observer=DIGEST)),
                         json.dumps(dict(spec=digest, observer=DIGEST, paired=True))]:
                path.write_text(data)
                self.assertFalse(load())
            path.write_text(json.dumps(dict(spec=digest, observer=DIGEST)))
            result = load()
            self.assertEqual(list(result), [group["id"]])
            self.assertEqual(result[group["id"]]["cases"], [row[0] for row in group["cases"]])
            self.assertEqual(result[group["id"]]["observer"], DIGEST[:12])

    def test_build_weights_and_ledger_coverage(self):
        plan = server.snapshot()
        client = plan["client"]
        areas = client["areas"]
        ledger = (server.HERE.parents[1] / "docs/matrix.md").read_text("utf-8")
        # Only the requirements table defines IDs. Other tables may contain
        # uppercase labels such as "HUD 3" in their first column.
        header, *rows = ledger.split("|ID|Lines|", 1)[1].split("\n\n", 1)[0].splitlines()
        self.assertIn("Required proof", header)
        ids = [row.split("|")[1] for row in rows[1:]]
        self.assertTrue(ids)
        self.assertTrue(all(name.isupper() for name in ids))
        expected = set(ids)
        self.assertEqual(len(ids), len(expected))
        self.assertEqual({ref for a in areas for ref in a["refs"].split()}, expected)
        self.assertEqual(len(areas), len({a["color"] for a in areas}))
        self.assertEqual(len(areas), len({a["id"] for a in areas}))
        self.assertNotIn("demo", [a["id"] for a in areas])
        weights = {}
        for a in areas:
            self.assertRegex(a["color"], "^#[a-f0-9]{6}$")
            self.assertTrue(a["items"])
            for state, weight, name, detail in a["items"]:
                self.assertIn(state, ("done", "active", "todo", "blocked"))
                self.assertGreater(weight, 0)
                self.assertTrue(name and detail)
            weights[a["id"]] = sum(i[1] for i in a["items"])
        self.assertEqual(sum(weights.values()) + client["demoPoints"], 1000)
        self.assertGreater(weights["game"], client["demoPoints"])
        self.assertTrue(all(len(v["cases"])==len(set(v["cases"])) and v["note"]
                           for v in client["observations"].values()))
        self.assertTrue(plan["tasks"])
        stages = client["timeline"]
        assigned = [key for s in stages for key in s.get("areas", [])]
        self.assertCountEqual(assigned, [a["id"] for a in areas] + ["demo"])
        for stage in stages:
            for area, early in stage.get("early", {}).items():
                names = [row[2] for a in areas if a["id"] == area for row in a["items"]]
                self.assertTrue(set(early) <= set(names))
        self.assertTrue(set(client["dependencies"]) <= {row[2] for a in areas for row in a["items"]})
        self.assertEqual(len(set(t[0] for t in plan["tasks"])), len(plan["tasks"]))

    def test_native_source(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)

            def write(name, text="one"):
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
                return path

            for empty in ("apps", "archive/crates"):
                (root / empty).mkdir(parents=True)
            write("archive/apps/studio/Cargo.toml")
            write("crates/demo/Cargo.toml")
            files = [
                write("archive/apps/studio/build.rs"),
                write("archive/apps/studio/src/paint.rs", "// comment\n \t\nfn main() {}\n"),
                write("archive/apps/studio/src/main.wgsl", "\n// shader\n\ncode"),
                write("crates/demo/src/inner/mod.rs"),
                write("crates/demo/tests/test.rs"),
                write("crates/demo/examples/example.rs"),
                write("plugins/fps.rs"),
            ]
            for i, path in enumerate(files):
                os.utime(path, (1700000000+i, 1700000000+i))
            for ignored in ("out/demo.rs", "archive/apps/studio/target/build.rs", "plugins/target/test.rs",
                            "archive/apps/studio/src/out/test.rs", "crates/demo/private/test.rs",
                            "archive/apps/studio/src/readme.txt", "archive/apps/studio/src/.hidden/data.rs"):
                write(ignored)
            totals, stamps = server.scan_source(root)
            self.assertEqual(totals, dict(files=7, rust=7, shaders=2, lines=9, packages=2,
                complete=True, latest=1700000006, recent=[
                    dict(path=p.relative_to(root).as_posix(), time=p.stat().st_mtime)
                    for p in reversed(files[-5:])]))
            self.assertEqual(stamps, {"paint.rs": 1700000001})
            for limit in ("SOURCE_ENTRIES", "SOURCE_FILE_BYTES", "SOURCE_BYTES"):
                with self.subTest(limit=limit), patch.object(server, limit, 0):
                    partial, _ = server.scan_source(root)
                    self.assertFalse(partial["complete"])
                    self.assertEqual((partial["files"], partial["latest"], partial["recent"]), (0, 0, []))
            write("crates/not-a-package/src/lib.rs")
            write("plugins/bad name.rs")
            write("plugins/invalid.rs").write_bytes(b"\xff")
            os.link(write("out/original.rs"), root / "plugins/linked.rs")
            partial, _ = server.scan_source(root)
            self.assertEqual(partial, {**totals, "complete": False})

    def test_redirected_source(self):
        with patch.object(Path, "lstat") as lookup:
            for mode, attributes in ((stat.S_IFLNK, 0), (stat.S_IFDIR, stat.FILE_ATTRIBUTE_REPARSE_POINT)):
                lookup.return_value.st_mode = mode
                lookup.return_value.st_file_attributes = attributes
                with self.assertRaises(OSError):
                    server.local_entry(Path("source"))

    def test_source_cache(self):
        with patch.object(server, "source_cache", None), patch.object(server, "scan_source") as scan, \
                patch.object(server.time, "monotonic", return_value=10) as clock:
            server.source_inventory()
            clock.return_value += 1
            server.source_inventory()
            scan.assert_called_once()
            clock.return_value += server.SOURCE_TTL
            server.source_inventory()
            self.assertEqual(scan.call_count, 2)

    def test_gallery_manifest(self):
        malformed = [
            None, [], {},
            {**manifest(), "path": "private.png"},
            {**manifest(), "revision": "AB01CD2"},
            {**manifest(), "revision": "ab01cd"},
            {**manifest(), "captured": "2026-02-30T08:09:10Z"},
            {**manifest(), "captured": "2026-12-16T08:09:10+01:00"},
            {**manifest(), "captured": "2026-12-16T08:09:10"},
            {**manifest(), "adapter": ""},
            {**manifest(), "adapter": "x" * 161},
            {**manifest(), "adapter": "local\nprivate"},
            {**manifest(), "adapter": "\ud800"},
            {**manifest(), "frames": []},
            {**manifest(), "frames": manifest()["frames"] * 2},
        ]
        for invalid in ({"id": "other"}, {"id": ["overview"]}, {"draws": True},
                        {"triangles": 2**53}, {"culled": -1}, {"resident_bytes": 42.0},
                        {"sha256": DIGEST.upper()}, {"sha256": "../private"}, {"path": "private.png"}):
            malformed.append({**manifest(), "frames": [{**manifest()["frames"][0], **invalid}]})
        invalid_bytes = [b"{", b"\xff", b" " * (server.GALLERY_MANIFEST_BYTES + 1),
                         b"[" * 2000 + b"]" * 2000,
                         json.dumps(manifest()).replace('"draws": 4', '"draws": 3, "draws": 4').encode()]
        invalid_bytes.extend(json.dumps(item).encode() for item in malformed)
        with TemporaryDirectory() as directory, patch.object(server, "OUTPUT", Path(directory).resolve()):
            path = server.OUTPUT / "gallery/current.json"
            path.parent.mkdir()
            self.assertIsNone(server.gallery_manifest())
            for data in invalid_bytes:
                with self.subTest(data=data[:250]):
                    path.write_bytes(data)
                    self.assertIsNone(server.gallery_manifest())
            current = manifest()
            current["captured"] = "2026-12-16T08:09:10+00:00"
            path.write_text(json.dumps(current), encoding="utf-8")
            self.assertEqual(server.gallery_manifest(), current)

    @unittest.skipUnless(os.environ.get("KESTREL_WATCHER_UI") == "1", "opt-in headless Chromium")
    def test_area_interactions(self):
        from playwright.sync_api import expect, sync_playwright

        http = ThreadingHTTPServer(("127.0.0.1", 0), server.Review)
        self.addCleanup(http.server_close)
        self.addCleanup(http.shutdown)
        threading.Thread(target=http.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{http.server_port}/"
        with patch.object(server, "PORT", http.server_port), TemporaryDirectory() as directory, \
                patch.object(server, "OUTPUT", Path(directory).resolve()), \
                patch.object(server, "STUDIO", server.OUTPUT / "fixture"), \
                patch.object(server, "ROOT", server.OUTPUT / "reviews"), \
                patch.object(report, "ROOT", server.ROOT), \
                patch.dict(server.STUDIO_FRAMES, dict.fromkeys(server.STUDIO_FRAMES, DIGEST)), \
                patch.object(server, "gallery_checks", {}), sync_playwright() as browser:
            report.record("advanced", "html", 1, "final", "Tested the visible preset.", element="welcome",
                          ratings=[82]*8, visual=[82]*5, reasons=["Visible on first open"]*9,
                          design="clear", stress="Tried a mistaken choice and returned.",
                          against="Feather", compare_on="navigation", match="comparable",
                          comparison="One click reopened my choices as I would expect in Feather.")
            smoke = server.STUDIO.parent / "smoke test"
            smoke.mkdir()
            for route in server.STUDIO_FRAMES:
                (smoke / Path(route).name).write_bytes(PNG)
            gallery = server.OUTPUT / "gallery"
            gallery.mkdir()
            (gallery / (DIGEST + ".png")).write_bytes(PNG)
            data = manifest()
            data["frames"].append(dict(data["frames"][0], id="wide"))
            index = gallery / "current.json"
            index.write_text(json.dumps(data), encoding="utf-8")
            chrome = browser.chromium.launch(channel="chromium", headless=True)
            page = chrome.new_page(viewport={"width": 390, "height": 740})
            page.set_default_timeout(6000)
            errors = []
            page.on("pageerror", lambda error: errors.append(error))
            page.context.route("**/*", lambda r: r.continue_() if r.request.url.startswith(base)
                               and r.request.method == "GET" else r.abort())
            page.goto(base + "#parity")
            comparison = page.locator("#people article").filter(has_text="Kestrel comparable vs Feather")
            comparison.wait_for(state="attached")
            self.assertIn("Competitor 8.15", comparison.text_content())
            comparison.get_by_text("Client comparison", exact=True).click()
            self.assertIn("Navigation estimates", comparison.inner_text())
            self.assertIn("One click reopened", comparison.inner_text())
            comparison.get_by_text("Client comparison", exact=True).click()
            page.wait_for_selector("#cases details")
            total_cases = page.locator("#cases section").count()
            self.assertGreater(total_cases, 0)
            page.click("#onlyTested")
            self.assertLess(page.locator("#cases section").count(), total_cases)
            self.assertEqual(page.inner_text("#harnessStat"),
                             f'{page.locator("#cases section").count()} / {total_cases} Kestrel checks')
            page.fill("#searchCase", "seams")
            matches = page.locator("#cases section").count()
            self.assertGreater(matches, 0)
            summary = page.locator('#cases details[data-group="render-seams"] summary')
            summary.focus()
            folder = server.OUTPUT / "harness-status"
            folder.mkdir()
            groups = json.loads((server.HERE.parent / "parity/render.json").read_text("utf-8"))
            group = next(g for g in groups if g["id"] == "render-seams")
            spec = sha256(json.dumps(group, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
            (folder / "render-seams.json").write_text(json.dumps(dict(spec=spec, observer=DIGEST)))
            page.locator("#latestRun").filter(has_text=group["name"]).wait_for()
            self.assertEqual(page.locator("#cases section").count(), matches)
            self.assertEqual(page.input_value("#searchCase"), "seams")
            self.assertTrue(summary.evaluate("s => s === document.activeElement && s.parentElement.open"))
            page.click('header [href="#timeline"]')
            self.assertEqual(page.locator("#phases details").count(), 7)
            plan = server.snapshot()
            expected = sum(len(a["items"]) for a in plan["client"]["areas"]) + len(plan["tasks"])
            self.assertEqual(page.locator('#phases button.task').count(), expected)
            page.click("#expandStages")
            self.assertEqual(page.locator("#phases details[open]").count(), 7)
            for mode in ("active", "open", "blocked"):
                page.click(f'[data-show="{mode}"]')
                visible = page.locator("#phases .task").evaluate_all("a=>a.map(el=>el.dataset.state)")
                self.assertTrue(visible)
                self.assertNotIn("done", visible)
                if mode != "open":
                    self.assertEqual(set(visible), {mode})
            task = '#phases [data-focus="game-Native game connection"]'
            for how in ("back", "link", "header"):
                page.press(task, "Enter")
                page.locator("#returnTask").wait_for()
                self.assertTrue(page.url.endswith("#parity"))
                if how == "back":
                    page.go_back()
                elif how == "link":
                    page.click("#returnTask")
                else:
                    page.click('header [href="#timeline"]')
                page.locator(task + ":focus").wait_for()
                self.assertTrue(page.url.endswith("#timeline"))
                self.assertEqual(page.get_attribute('[data-show="blocked"]', "aria-pressed"), "true")
            page.click('[data-show="all"]')
            page.select_option("#jumpArea", "scene")
            self.assertTrue(page.locator("#areaInfo:focus").count())
            page.keyboard.press("Tab")
            self.assertTrue(page.locator("#backToAreas:focus").count())
            page.keyboard.press("Enter")
            self.assertTrue(page.locator("#areas [data-area=scene]:focus").count())
            page.keyboard.press("ArrowUp")
            self.assertTrue(page.locator("#areas [data-area=game]:focus").count())
            page.keyboard.press("ArrowDown")
            page.keyboard.press("Enter")
            self.assertTrue(page.locator("#areaInfo:focus").count())
            page.press("#feature [data-key=wide]", "Enter")
            page.locator("#feature img").evaluate("img => img.decode()")
            index.unlink()
            page.get_by_text("No verified scene capture yet").wait_for()
            index.write_text(json.dumps(data), encoding="utf-8")
            page.locator('#feature img[src*="wide.png"]').evaluate("img => img.decode()")
            # Each area has its own evidence. Navigate through actual controls
            # and make sure the harness browser stays scoped to the game.
            selectors = {
                "hud": '[data-key="compact"]',
                "plugins": '[data-key="selected-fps"]',
                "shaders": '[data-key="Checkerboard"]',
                "home": 'a[href$="#profiles"]',
                "privacy": 'a[href$="#firewall"]',
                "release": "details code",
                "demo": 'a[href$="#welcome"]',
            }
            self.assertEqual(page.locator("#areas button").count(), len(selectors) + 2)
            launcher_drafts = ("profiles", "accounts", "welcome", "servers", "quick", "settings", "video", "themes", "files")
            connected = launcher_drafts + ("title", "worlds", "firewall", "plugins")
            for area, selector in selectors.items():
                page.click(f"#areas [data-area={area}]")
                self.assertTrue(page.is_hidden("#parity"))
                self.assertEqual(page.locator("#areaInfo").get_attribute("data-area"), area)
                self.assertEqual(page.locator("#feature " + selector).count(), 1, area)
                if area in {"home", "demo"}:
                    for screen in ("", *launcher_drafts):
                        fragment = "#" + screen if screen else ""
                        link = f'a[href="/demo/workspace.html{fragment}"]'
                        self.assertEqual(page.locator("#feature " + link).count(), 1, (area, screen))
                        self.assertEqual(page.locator("#open " + link).count(), 1, screen)
                    self.assertEqual(page.locator('#feature a[href="/demo/stage.html#home"]').count(), 1)
                if area == "demo":
                    for screen in (*connected, "home"):
                        draft_file = "stage" if screen == "home" else "workspace"
                        path = f'demo/{draft_file}.html#{screen}'
                        self.assertEqual(page.locator(f'#open a[href="/{path}"]').count(), 1, screen)
                        with page.context.expect_page() as opened:
                            page.click(f'#feature a[href="/{path}"]')
                        draft = opened.value
                        try:
                            main = draft.locator(f'#main[data-route="{screen}"]')
                            main.get_by_role("heading", level=2 if screen == "quick" else 1).first.wait_for(timeout=6000)
                            self.assertEqual(draft.locator("html[data-workspace]").count(), int(screen != "home"))
                            self.assertEqual(draft.url, base + path)
                            if screen == "title":
                                draft.get_by_role("button", name="Singleplayer", exact=True).click(timeout=6000)
                            if screen in {"title", "worlds"}:
                                draft.locator('#main[data-route="worlds"]').get_by_role(
                                    "button", name="Play Pine Ridge", exact=True).wait_for(timeout=6000)
                            if screen == "servers":
                                meadow = main.get_by_role("button", name="Join Meadow", exact=True)
                                meadow.wait_for(timeout=6000)
                                main.get_by_role("searchbox", name="Search servers").fill("Summit", timeout=6000)
                                meadow.wait_for(state="hidden", timeout=6000)
                                main.get_by_role("button", name="Join Summit", exact=True).wait_for(timeout=6000)
                            if screen == "quick":
                                main.get_by_role("button", name="Resume", exact=True).click(timeout=6000)
                                draft.locator('#main[data-route="world"]').wait_for(timeout=6000)
                                draft.keyboard.press("ShiftRight")
                                main.get_by_role("searchbox", name="Search quick settings").wait_for(timeout=6000)
                            if screen == "settings":
                                search = main.get_by_role("searchbox", name="Find a setting")
                                search.fill("Master volume", timeout=6000)
                                search.press("Enter", timeout=6000)
                                audio = draft.locator('#main[data-route="audio"]')
                                expect(audio.get_by_role("slider", name="Master volume")).to_be_focused()
                            if screen == "video":
                                expect(main.get_by_role("combobox", name="Graphics device")).to_be_visible()
                        finally:
                            draft.close()
                    # An older watcher has no workspace flag. Verify the link
                    # switch on the next poll without contacting the fallback.
                    legacy = server.snapshot()
                    legacy.pop("workspace")
                    page.route("**/plan", lambda r: r.fulfill(json=legacy))
                    for screen in connected:
                        link = f'a[href="http://127.0.0.1:47893/#{screen}"]'
                        page.locator("#feature " + link).wait_for()
                        page.locator("#open " + link).wait_for()
                    page.unroute("**/plan")
                    page.locator('#feature a[href="/demo/workspace.html#accounts"]').wait_for()
                if area == "shaders":
                    self.assertEqual(page.locator('#feature a[href="/demo/workspace.html#video"]').count(), 1)
                    for preset in ("potato", "competitive", "balanced", "cinematic"):
                        key = "daylight-" + preset
                        page.locator(f"#feature [data-key={key}]").press("Enter")
                        image = page.locator("#feature img")
                        image.evaluate("img => img.decode()")
                        self.assertEqual(image.get_attribute("src"), f"/studio/{key}.png")
                    self.assertIn("7.03 MiB", page.locator("#feature").inner_text())
                if area in {"hud", "plugins"}:
                    for button in page.locator("#feature [data-key]").all():
                        button.press("Enter")
                        image = page.locator("#feature img")
                        image.evaluate("img => img.decode()")
                        self.assertEqual(image.get_attribute("src"), f"/studio/{button.get_attribute('data-key')}.png")
                self.assertTrue(page.url.endswith("#area-" + area))
                self.assertFalse(page.evaluate("document.documentElement.scrollWidth > innerWidth"))
            page.click("#areas [data-area=scene]")
            self.assertEqual(page.get_attribute("#feature [data-key=wide]", "aria-pressed"), "true")
            page.click("#projectStats button")
            self.assertTrue(page.is_hidden("#feature"))
            self.assertTrue(page.is_visible("#parity"))
            self.assertEqual(page.locator("#cases section").count(), matches)
            self.assertEqual(page.input_value("#searchCase"), "seams")
            page.click("#zoom")
            for segment in page.locator("#totalTrack button").all():
                segment.press("Space")
                self.assertEqual(page.get_attribute("#areaInfo", "data-area"), segment.get_attribute("data-area"))
            # Reviewer reports stay visible but never supply or inflate the running count.
            report.record("basic", "html", 1, "testing", "Checked plugin search.", element="plugins")
            page.click("#run summary")
            roster = server.OUTPUT / "agents.json"
            running = {"basic": "Review plugins", "transport": "Check partial reads"}
            def check_count(expected, observed, tasks):
                roster.write_text(json.dumps(dict(observed=observed, running=tasks)))
                for stats in ("projectStats", "stats"):
                    page.locator(f"#{stats} > div").filter(has_text="Active subagents").get_by_text(
                        expected, exact=True).wait_for()
                page.locator("#feeds").get_by_text("Checked plugin search.", exact=False).wait_for()
            check_count("2", time.time(), running)
            self.assertEqual(page.locator("#work b").filter(has_text="· active").count(), 2)
            self.assertIn("Check partial reads", page.inner_text("#work"))
            page.route("**/plan", lambda route: route.abort())
            page.locator("#live.bad").wait_for()
            self.assertNotIn("· active", page.inner_text("#work"))
            self.assertEqual(page.locator("#stats b").first.inner_text(), "—")
            page.unroute("**/plan")
            page.locator("#work b").filter(has_text="transport").wait_for()
            check_count("0", time.time(), {})
            check_count("—", time.time() - server.AGENT_TTL, running)
            self.assertNotIn("· active", page.inner_text("#work"))
            self.assertFalse(page.evaluate("document.documentElement.scrollWidth > innerWidth"))
            self.assertFalse(errors)
            chrome.close()

    def test_gallery_and_studio_routes(self):
        for route, digest in server.STUDIO_FRAMES.items():
            self.assertRegex(digest, r"^[0-9a-f]{64}$")
            artifact = server.STUDIO.parent / "smoke test" / route.removeprefix("/studio/")
            if artifact.is_file():
                self.assertTrue(server.read_png(artifact, digest))
        http = ThreadingHTTPServer(("127.0.0.1", 0), server.Review)
        self.addCleanup(http.server_close)
        self.addCleanup(http.shutdown)
        port = http.server_address[1]
        base = f"http://127.0.0.1:{port}"
        threading.Thread(target=http.serve_forever, daemon=True).start()

        def get(path, code=200, kind="application/json", **headers):
            try:
                with urlopen(Request(base + path, headers=headers), timeout=2) as response:
                    self.assertEqual(response.status, code)
                    self.assertEqual(response.headers.get_content_type(), kind)
                    self.assertEqual(response.headers["X-Content-Type-Options"], "nosniff")
                    self.assertEqual(response.headers["Cross-Origin-Resource-Policy"], "same-origin")
                    return response.read()
            except HTTPError as exc:
                self.assertEqual(exc.code, code)
                exc.close()

        with TemporaryDirectory() as directory, patch.object(server, "PORT", port), \
                patch.object(server, "OUTPUT", Path(directory).resolve()), \
                patch.object(server, "STUDIO", Path(directory).resolve() / "build/studio"), \
                patch.object(server, "gallery_checks", {}):
            gallery = server.OUTPUT / "gallery"
            gallery.mkdir()
            index = gallery / "current.json"
            image = gallery / (DIGEST + ".png")
            route = f"/gallery/overview.png?v={DIGEST}"
            self.assertIsNone(json.loads(get("/plan"))["gallery"])
            get(route, 404)
            current = manifest()
            index.write_text(json.dumps(current), encoding="utf-8")
            self.assertIsNone(json.loads(get("/plan"))["gallery"])
            get(route, 404)
            image.write_bytes(PNG)
            with patch.object(server, "read_png", wraps=server.read_png) as verify:
                self.assertEqual(json.loads(get("/plan"))["gallery"], current)
                self.assertEqual(json.loads(get("/plan"))["gallery"], current)
                verify.assert_called_once()
                self.assertEqual(get(route, kind="image/png"), PNG)
                self.assertEqual(verify.call_count, 2)
            for path in (f"/gallery/detail.png?v={DIGEST}", f"/gallery/{DIGEST}.png?v={DIGEST}",
                         f"/gallery/../{DIGEST}.png?v={DIGEST}", f"/gallery/%2e%2e/overview.png?v={DIGEST}",
                         f"/gallery/overview.png?v={DIGEST.upper()}", f"{route}&extra=1", f"{route}&v={DIGEST}",
                         "/gallery/overview.png", "/gallery/current.json", f"/out/gallery/{DIGEST}.png"):
                with self.subTest(path=path):
                    get(path, 404)
            get(route, 403, Host="untrusted.invalid")
            with patch.object(server, "PNG_BYTES", len(PNG) - 1):
                self.assertIsNone(json.loads(get("/plan"))["gallery"])
                get(route, 404)
            image.write_bytes(PNG[:-1] + bytes([PNG[-1] ^ 1]))
            get(route, 404)
            self.assertIsNone(json.loads(get("/plan"))["gallery"])
            foreign = b"arbitrary bytes"
            foreign_digest = sha256(foreign).hexdigest()
            (gallery / (foreign_digest + ".png")).write_bytes(foreign)
            index.write_text(json.dumps(manifest(foreign_digest)), encoding="utf-8")
            self.assertIsNone(json.loads(get("/plan"))["gallery"])
            get(f"/gallery/overview.png?v={foreign_digest}", 404)
            image.write_bytes(PNG)
            get(route, 404)
            index.write_text(json.dumps(current), encoding="utf-8")
            os.link(image, server.OUTPUT / "second-link.png")
            get(route, 404)
            self.assertIsNone(json.loads(get("/plan"))["gallery"])

            smoke = server.STUDIO.parent / "smoke test"
            smoke.mkdir(parents=True)
            with patch.dict(server.STUDIO_FRAMES, {"/studio/first.png": DIGEST}):
                get("/studio/first.png", 404)
                (smoke / "first.png").write_bytes(PNG)
                (smoke / "compact.png").write_bytes(PNG)
                (smoke / "other.png").write_bytes(PNG)
                self.assertEqual(get("/studio/first.png", kind="image/png"), PNG)
                get("/studio/compact.png", 404)
                get("/studio/other.png", 404)
                get("/studio/first.png?v=" + DIGEST, 404)
                get("/studio/../first.png", 404)

    def test_gallery_reparse_components(self):
        with TemporaryDirectory() as directory, patch.object(server, "OUTPUT", Path(directory).resolve() / "out"):
            path = server.OUTPUT / "gallery/current.json"
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(manifest()), encoding="utf-8")
            original = Path.lstat
            with patch.object(Path, "lstat", autospec=True) as lookup:
                for replaced in (server.OUTPUT, path.parent, path):
                    for mode, attributes in ((stat.S_IFLNK, 0),
                                             (stat.S_IFDIR, stat.FILE_ATTRIBUTE_REPARSE_POINT)):
                        with self.subTest(path=replaced, mode=mode):
                            redirected = unittest.mock.Mock(st_mode=mode, st_file_attributes=attributes)
                            lookup.side_effect = lambda entry: redirected if entry == replaced else original(entry)
                            self.assertIsNone(server.gallery_manifest())

    def test_personal_fit(self):
        self.assertEqual(rubric.compose([100, 90, 60, 80, 95], [70]*8), [85]+[70]*8)
        with self.assertRaises(ValueError):
            rubric.compose([100], [80]*8)
        with self.assertRaises(ValueError):
            rubric.compose([80]*5, [80]*9)
        count = len(rubric.CRITERIA)
        self.assertEqual(count, 9)
        for role in report.ROLES:
            self.assertEqual(sum(rubric.WEIGHTS[role]), 100)
            self.assertEqual(rubric.score(role, [100]*count), 10)
            self.assertEqual(rubric.score(role, [0]*count), 0)
            self.assertEqual(rubric.score(role, [73]*count), 7.3)
            for val in (-1, 101, 20.5, "50", False):
                with self.assertRaises(ValueError):
                    rubric.score(role, [val]*count)
            with self.assertRaises(ValueError):
                rubric.score(role, [100]*4)
        self.assertAlmostEqual(rubric.score("basic", [100,100,100,100,0,100,100,100,100]), 9.1)
        self.assertAlmostEqual(rubric.score("expert", [100,100,100,100,0,100,100,100,100]), 7.9)
        refs = rubric.public()['competitor']
        self.assertEqual(refs['basic']['values'][4], 97)
        self.assertEqual(refs['expert']['values'][1], 98)
        with patch.dict(rubric.ESTIMATES, {}, clear=True):
            self.assertEqual(rubric.score("basic", [80]*count), 8)

    def test_scoped_reviews(self):
        with TemporaryDirectory() as temp, patch.object(report, "ROOT", Path(temp)), \
                patch.object(server, "ROOT", Path(temp)):
            initial = dict(element="welcome", ratings=[80]*8, visual=[80]*5,
                           reasons=["My prior observations"]*9, design="revise",
                           stress="Reopened my saved setup and saw an extra chooser.",
                           compare_on="navigation", match="weaker",
                           comparison="The previous chooser took longer than the estimated Lunar path.")
            for role in report.ROLES:
                report.record(role, "html", 16, "final", "My prior critique for "+role, **initial)
                ctx = retest.context(report.ROOT, report.PLAN, role, "html", "welcome", 17)
                brief = "\n".join(retest.brief(ctx))
                self.assertIn("My prior critique for "+role, brief)
                self.assertIn("8.000/10", brief)
                self.assertIn("Competitor", brief)
                self.assertIn(retest.PROMPTS[role], brief)
                self.assertIn("navigation / weaker", brief)
                self.assertIn(f"Lunar {ctx['client_score']:.3f}/10", brief)
                self.assertIn(f"Competitor {ctx['average']['total']:.3f}/10", brief)
                rows = {line.split(" | ")[0]: line.split(" | ") for line in brief.splitlines() if " | " in line}
                self.assertEqual(rows["Navigation"][3:], [f"{ctx['reference'][2]}%",
                                                         f"{ctx['average']['values'][2]}%", "navigation"])
                self.assertEqual(rows["Visual design"][-1], "type, states")
                self.assertEqual(rows["Customization"][-1], "fixed")
                self.assertIn(ctx["changes"]["reopen"]["task"], brief)
                self.assertIsNone(retest.context(report.ROOT, report.PLAN, role, "native", "welcome", 17)["base"])
                self.assertIsNone(retest.context(report.ROOT, report.PLAN, role, "html", "home", 17)["base"])
                with self.assertRaises(ValueError):
                    retest.context(report.ROOT, report.PLAN, role, "html", "welcome", 17, "Feather")
            checks = [("reopen","Home reopened the controls with one action."),
                      ("scope","The profile was visible at compact width.")]
            updates = [("reopen","navigation","90","The second chooser is gone at both sizes."),
                       ("scope","type","85","The profile name fits without wrapping.")]
            args = ("basic", "html", 17, "final", "Tested the same task at both sizes.")
            opts = dict(element="welcome", base=16, checks=checks, adjust=updates,
                        prior="The extra chooser was removed. The profile wording remains unclear.",
                        design="revise", stress=initial["stress"], compare_on="navigation", match="comparable",
                        comparison="Edit look now opens the controls directly as I would expect from Lunar.")
            for invalid in [dict(base=15),dict(visual=[80]*5),dict(ratings=[85]*8),
                            dict(match=None),dict(match="best"),dict(compare_on="identity"),
                            dict(checks=checks[:1]),dict(checks=checks*2),dict(adjust=updates*2),
                            dict(adjust=[("reopen","identity","88","Unrelated identity edit.")]),
                            dict(adjust=[("scope","type","85","")]),dict(prior=None),dict(comparison=None)]:
                with self.assertRaises(ValueError):
                    report.record(*args, **(opts | invalid))
            report.record(*args, **opts)
            with self.assertRaises(ValueError):
                report.record(*args, **opts)
            report.record("advanced", *args[1:], **(opts | dict(adjust=None)))
            latest = {e["role"]: e for e in server.events() if e["revision"] == 17}
            self.assertEqual(latest["basic"]["visual"], [80,85,80,80,80])
            self.assertEqual(latest["basic"]["ratings"], [81,80,90]+[80]*6)
            self.assertEqual(latest["advanced"]["ratings"], [80]*9)
            self.assertEqual(latest["advanced"]["score"], 8.0)
            self.assertEqual(latest["basic"]["retest"]["updates"]["type"]["before"], 80)
            self.assertEqual(latest["basic"]["comparison"]["client"], "Lunar")
            self.assertEqual(latest["basic"]["comparison"]["estimate"], 91)
            self.assertEqual(latest["basic"]["comparison"]["match"], "comparable")
            self.assertEqual(latest["basic"]["reasons"][8], initial["reasons"][8])
            # An edited record with an internally valid weighted total still cannot
            # award points for an untouched field.
            log = report.ROOT / "basic.jsonl"
            rows = log.read_text("utf-8").splitlines()
            bogus = json.loads(rows[-1])
            bogus["ratings"][8] += 1
            bogus["score"] = rubric.score("basic", bogus["ratings"])
            log.write_text(rows[0]+"\n"+json.dumps(bogus)+"\n", "utf-8")
            self.assertFalse(any(e["role"]=="basic" and e["revision"]==17 for e in server.events()))

    def test_client_choice_is_personal_and_independent_of_score(self):
        with TemporaryDirectory() as temp, patch.object(report, "ROOT", Path(temp)), \
                patch.object(server, "ROOT", Path(temp)):
            for role, client in zip(report.ROLES, ("Feather", "Badlion", "Lunar")):
                first = retest.context(report.ROOT, report.PLAN, role, "html", "welcome", 1, client)
                brief = "\n".join(retest.brief(first))
                self.assertIn(f"expected {client} path", brief)
                self.assertIn("composition, type, imagery, identity, states", brief)
                self.assertIn(f"{client} {first['client_score']:.3f}/10", brief)
                self.assertIn(f"Competitor {first['average']['total']:.3f}/10", brief)
                report.record(role, "html", 1, "final", "Testing a visible preset.", element="welcome",
                              ratings=[82]*8, visual=[82]*5, reasons=["Visible on first open"]*9,
                              design="clear", stress="Tried a mistaken choice and returned.",
                              against=client, compare_on="states", match="uncertain",
                              comparison="I found the checkmark, but cannot recall a comparable control.")
                ctx = retest.context(report.ROOT, report.PLAN, role, "html", "welcome", 2)
                self.assertEqual(ctx["client"], client)
                self.assertEqual(ctx["base"]["score"], 8.2)
            self.assertEqual(len(server.events()), 3)
            for event in server.events():
                ref = event["comparison"]
                self.assertEqual(ref["criterion"], "Visual design")
                self.assertEqual(ref["estimate"], rubric.ESTIMATES[event["role"]][ref["client"]][0])
            file = report.ROOT / "basic.jsonl"
            forged = json.loads(file.read_text("utf8"))
            forged["comparison"]["average"] = 10
            file.write_text(json.dumps(forged), "utf8")
            self.assertEqual(len(server.events()), 2)

    def test_reports(self):
        with TemporaryDirectory() as temp, patch.object(report, "ROOT", Path(temp)), \
                patch.object(server, "ROOT", Path(temp)):
            args = ("basic", "html", 2, "final", "Observed example")
            with self.assertRaises(ValueError):
                report.record(*args, element="welcome", ratings=[100]*8, visual=[100]*5, design="clear")
            report.record(*args, element="welcome", ratings=[90]*8, visual=[90]*5, reasons=["Observed"]*9,
                          compare_on="composition", match="comparable",
                          comparison="The first choice was as visible as the expected Lunar preset.",
                           design="revise", stress="Tried a mistaken choice and returned.")
            report.record("basic", "html", 2, "moment", "I pressed Back and saw my choice.",
                          element="welcome", reaction="relieved")
            event, = server.events()
            self.assertEqual(event["state"], "final")
            self.assertEqual(event["moments"][0]["reaction"], "relieved")
            self.assertEqual(event["score"], 9)
            self.assertEqual(event["design"], "revise")
            self.assertEqual(len(event["reasons"]), 9)
            event["score"] = 10
            (Path(temp) / "basic.jsonl").write_text(json.dumps(event), encoding="utf-8")
            self.assertEqual(server.events(), [])

    @unittest.skipUnless(server.os.name == "nt" and server.STUDIO.exists(),
                         "Requires the local Windows proof")
    def test_packaged_build(self):
        self.assertTrue(server.verified())
        client = json.loads((server.HERE / "client.json").read_text("utf-8"))
        archive = server.STUDIO.parent / (server.PACKAGE + ".zip")
        self.assertEqual(client["evidence"]["release"]["checksum"], sha256(archive.read_bytes()).hexdigest().upper())
        from zipfile import ZipFile
        with ZipFile(archive) as package:
            for name in ("kestrel-shaders.exe", "daylight.json"):
                self.assertIn(server.PACKAGE + "/" + name, package.namelist())
        revision = json.loads((server.STUDIO / "build.json").read_text("utf-8"))["revision"]
        # The verified Studio archive can predate the tested client source.
        self.assertEqual(client["evidence"]["release"]["revision"], revision)
        checkpoint = client["checkpoint"]
        self.assertRegex(checkpoint, r"^[0-9a-f]{7,40}$")
        root = server.HERE.parent.parent
        if (root / ".git").exists():
            for commit in (checkpoint, revision):
                subprocess.run(["git", "merge-base", "--is-ancestor", commit, "HEAD"],
                               cwd=root, check=True)
        frames = json.loads((server.STUDIO.parent / "smoke test/Daylight presets/summary.json").read_text())["frames"]
        smoke = server.STUDIO.parent / "smoke test"
        for name, reference in (("local", "daylight-cinematic"), ("cleared", "daylight-potato"),
                                ("built-in", "grayscale")):
            self.assertEqual((smoke / f"Profile {name}/preview.png").read_bytes(),
                             (smoke / f"{reference}.png").read_bytes())
        saved = json.loads((smoke / "Shader profiles/profiles.json").read_bytes())
        self.assertEqual(saved["selected"], 1)
        refs = {p["id"]: p["references"] for p in saved["profiles"]}
        self.assertEqual(refs[1]["shader_settings"], {
            "sha256": sha256((server.STUDIO / "daylight.json").read_bytes()).hexdigest(),
            "preset": "balanced", "overrides": {"saturation": 0}})
        self.assertNotIn("shader_settings", refs[2])
        self.assertIsNone(refs[2]["shader"])
        self.assertEqual((smoke / "Live preview/preview.png").read_bytes(),
                         (smoke / "daylight-balanced.png").read_bytes())
        world = (smoke / "world-only.png").read_bytes()
        self.assertTrue(world.startswith(server.PNG_SIGNATURE))
        self.assertNotEqual(world, (smoke / "daylight-potato.png").read_bytes())
        reload_log = (smoke / "shader-watch.log").read_text("utf-8")
        self.assertIn("0 passes, 0 scratch bytes, 0 planned samples", reload_log)
        self.assertIn("Invalid setting for fog_span", reload_log)
        expected = [[f["id"],f["passes"],f["scratch_bytes"],f["samples"]] for f in frames]
        self.assertEqual(expected, [[key,*costs] for key,_,*costs in client["evidence"]["shaders"]["presets"]])
        for key, *_ in expected:
            self.assertIn(f"/studio/daylight-{key}.png", server.STUDIO_FRAMES)
        sums = (server.STUDIO / "SHA256SUMS").read_text("utf-8")
        for name, digest in server.ARTIFACTS.items():
            self.assertIn(f"{digest.upper()}  {name}", sums.splitlines())
        with patch.dict(server.ARTIFACTS, {"kestrel-studio.exe": "0" * 64}):
            self.assertFalse(server.verified())

    def test_local_only(self):
        http = ThreadingHTTPServer(("127.0.0.1", 0), server.Review)
        self.addCleanup(http.server_close)
        port = http.server_address[1]
        base = f"http://127.0.0.1:{port}"
        threading.Thread(target=http.serve_forever, daemon=True).start()
        self.addCleanup(http.shutdown)
        with patch.object(server, "PORT", port), patch.object(server, "studio_process", None), \
                patch.object(server.subprocess, "Popen") as spawn:
            def request(path, status=200, data=None, **headers):
                try:
                    with urlopen(Request(base+path, data, headers), timeout=2) as res:
                        self.assertEqual(res.status, status)
                        return res.read()
                except HTTPError as e:
                    self.assertEqual(e.code, status)
                    e.close()

            self.assertIn(server.TOKEN.encode(), request("/"))
            plan = json.loads(request("/plan"))
            suites = json.loads(request("/parity"))
            self.assertEqual(set(suites), {"pvp", "client", "world", "render"})
            self.assertTrue(all(groups and groups[0]["cases"] for groups in suites.values()))
            available = {g["id"]: {c[0] for c in g["cases"]} for groups in suites.values() for g in groups}
            for key, data in plan["client"]["observations"].items():
                self.assertTrue(set(data["cases"]) <= available[key])
            request("/parity/compare.py", 404)
            request("/parity?file=world.json", 404)
            request("/agents.json", 404)
            request("/out/agents.json", 404)
            self.assertTrue(set(plan["finished"]) <= set(x[0] for x in plan["tasks"]))
            source = plan["source"]
            self.assertTrue(source["complete"])
            self.assertGreater(source["rust"], 0)
            self.assertGreater(source["shaders"], 0)
            self.assertEqual(source["lines"], source["rust"] + source["shaders"])
            for name in ("paint.rs", "bitmap.rs", "gpu.rs", "session.rs", "pacing.rs"):
                self.assertGreater(plan["changed"][name], 0)
            for path in server.PREVIEWS:
                self.assertTrue(request("/demo/"+path))
            request("/demo/../TODO.md", 404)
            request("/demo/%2e%2e/TODO.md", 404)
            request("/", 403, Host="untrusted.invalid")
            request("/open-studio", 404)
            good = {"Origin": base, "Sec-Fetch-Site": "same-origin", "X-Kestrel": server.TOKEN}
            for key in good:
                request("/open-studio", 403, b"", **{**good, key: "invalid"})
            request("/open-studio", 403, b"command", **good)
            request("/open-studio?data=other", 403, b"", **good)
            with patch.object(server, "verified", return_value=False):
                request("/open-studio", 412, b"", **good)
            spawn.assert_not_called()
            package = "Kestrel-Studio-0.1.0-dev.1-win64"
            current = server.DISTRIBUTION / "20261217-131052-809" / package
            previous = server.DISTRIBUTION / "20261216-195237-406" / package / "data"
            self.assertEqual(server.STUDIO, current)
            self.assertEqual(server.PREVIOUS_DATA, previous)
            with TemporaryDirectory() as temp, patch.object(server, "verified", return_value=True), \
                    patch.object(server, "PREVIOUS_DATA", Path(temp).resolve() / "data"), \
                    patch.object(server.subprocess, "CREATE_NO_WINDOW", 0, create=True):
                exe = str(current / "kestrel-studio.exe")
                self.assertEqual(server.studio_command(), [exe])
                server.PREVIOUS_DATA.mkdir()
                spawn.return_value.poll.return_value = None
                request("/open-studio", 204, b"", **good)
                request("/open-studio", 409, b"", **good)
                self.assertEqual(spawn.call_count, 1)
                self.assertEqual(spawn.call_args.args, ([exe, "--data", str(server.PREVIOUS_DATA)],))
                self.assertEqual(spawn.call_args.kwargs["cwd"], current)


if __name__ == "__main__":
    unittest.main()
