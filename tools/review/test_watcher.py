"""Isolated loopback smoke test. Never opens a desktop window."""
import json
import threading
import unittest
from unittest.mock import patch
from urllib.request import Request, urlopen
from urllib.error import HTTPError
from http.server import ThreadingHTTPServer

import server


class Watcher(unittest.TestCase):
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
