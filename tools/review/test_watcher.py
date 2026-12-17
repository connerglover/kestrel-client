"""Isolated loopback smoke test. Never opens a desktop window."""
import json
import os
import stat
import threading
import unittest
from unittest.mock import patch
from urllib.request import Request, urlopen
from urllib.error import HTTPError
from http.server import ThreadingHTTPServer

import server
import rubric
import report
from pathlib import Path
from tempfile import TemporaryDirectory


class Watcher(unittest.TestCase):
    def test_build_weights_and_ledger_coverage(self):
        plan = server.snapshot()
        client = plan["client"]
        areas = client["areas"]
        ledger = (server.HERE.parents[1] / "docs/matrix.md").read_text("utf-8")
        expected = {s.split("|")[1] for s in ledger.splitlines()
                    if s.startswith("|") and s.split("|")[1].isupper()} - {"ID"}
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
        self.assertEqual(len(set(t[0] for t in plan["tasks"])), len(plan["tasks"]))

    def test_native_source(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)

            def write(name, text="one"):
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
                return path

            write("apps/studio/Cargo.toml")
            write("crates/demo/Cargo.toml")
            files = [
                write("apps/studio/build.rs"),
                write("apps/studio/src/paint.rs", "// comment\n \t\nfn main() {}\n"),
                write("apps/studio/src/main.wgsl", "\n// shader\n\ncode"),
                write("crates/demo/src/inner/mod.rs"),
                write("crates/demo/tests/test.rs"),
                write("crates/demo/examples/example.rs"),
                write("plugins/fps.rs"),
            ]
            for i, path in enumerate(files):
                os.utime(path, (1700000000+i, 1700000000+i))
            for ignored in ("out/demo.rs", "apps/studio/target/build.rs", "plugins/target/test.rs",
                            "apps/studio/src/out/test.rs", "crates/demo/private/test.rs",
                            "apps/studio/src/readme.txt", "apps/studio/src/.hidden/data.rs"):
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

    def test_reports(self):
        with TemporaryDirectory() as temp, patch.object(report, "ROOT", Path(temp)), \
                patch.object(server, "ROOT", Path(temp)):
            args = ("basic", "html", 2, "final", "Observed example")
            with self.assertRaises(ValueError):
                report.record(*args, element="welcome", ratings=[100]*8, visual=[100]*5, design="clear")
            report.record(*args, element="welcome", ratings=[90]*8, visual=[90]*5, reasons=["Observed"]*9,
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
            current = server.DISTRIBUTION / "20261216-215011-184" / package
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
