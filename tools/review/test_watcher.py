"""Isolated loopback smoke test. Never opens a desktop window."""
import json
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
            self.assertTrue(set(plan["finished"]) <= set(x[0] for x in plan["tasks"]))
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
            with patch.object(server, "verified", return_value=False):
                request("/open-studio", 412, b"", **good)
            spawn.assert_not_called()
            with patch.object(server, "verified", return_value=True):
                spawn.return_value.poll.return_value = None
                request("/open-studio", 204, b"", **good)
                request("/open-studio", 409, b"", **good)
                self.assertEqual(spawn.call_count, 1)
                self.assertEqual(spawn.call_args.args, ([str(server.STUDIO / "kestrel-studio.exe")],))


if __name__ == "__main__":
    unittest.main()
