# SPDX-License-Identifier: GPL-3.0-only
"""Exercise the local dashboard over loopback on an ephemeral port."""

import http.client
import json
import threading
import unittest

import serve


class DashboardServerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        server = cls.enterClassContext(serve.Server(("127.0.0.1", 0)))
        cls.address = server.server_address
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        cls.addClassCleanup(worker.join, 5)
        cls.addClassCleanup(server.shutdown)

    def request(self, path, status=200, *, method="GET", headers=None):
        connection = http.client.HTTPConnection(*self.address, timeout=5)
        try:
            connection.request(method, path, headers=headers or {})
            response = connection.getresponse()
            self.assertIn(response.status, (status,) if isinstance(status, int) else status)
            return response.headers, response.read()
        finally:
            connection.close()

    def test_public_files(self):
        headers, body = self.request("/")
        self.assertEqual(headers.get_content_type(), "text/html")
        self.assertIn(b"<html", body.lower())
        for path in (
            "/panel.css",
            "/panel.js",
            "/prototypes/hud.html",
            "/docs/matrix.md",
            "/tools/dashboard/panel.css",
            "/tools/dashboard/index.html",
            "/tools/dashboard/panel.js",
            "/tools/dashboard/renders/dawn.png",
        ):
            with self.subTest(path=path):
                _, content = self.request(path)
                self.assertTrue(content)

    def test_evidence_documents(self):
        for name in ("display-sdk", "host-checks", "profiles", "notice-gaps"):
            path = f"/docs/{name}.md"
            with self.subTest(path=path):
                headers, body = self.request(path)
                self.assertEqual(headers.get_content_type(), "text/plain")
                self.assertEqual(headers.get_content_charset(), "utf-8")
                self.assertEqual(body, (serve.ROOT / path[1:]).read_bytes())
                self.request(path + ".bak", 404)

    def test_state_revalidation(self):
        headers, body = self.request("/api/state")
        self.assertEqual(headers.get_content_type(), "application/json")
        self.assertIsInstance(json.loads(body), dict)
        etag = headers.get("ETag")
        self.assertTrue(etag)
        _, unchanged = self.request("/api/state", 304, headers={"If-None-Match": etag})
        self.assertEqual(unchanged, b"")

    def test_rejects_untrusted_host_and_origin(self):
        for headers in ({"Host": "example.invalid"}, {"Origin": "https://example.invalid"}):
            with self.subTest(headers=headers):
                self.request("/api/state", 403, headers=headers)

    def test_no_directory_or_repository_access(self):
        for path in (
            "/../docs/matrix.md",
            "/tools/dashboard/%2e%2e/%2e%2e/docs/matrix.md",
            "/.git/config",
            "/Cargo.toml",
            "/tools/dashboard/",
            "/tools/dashboard/serve.py",
            "/tools/dashboard/panel.css.bak",
            "/api/state/extra",
        ):
            with self.subTest(path=path):
                self.request(path, 404)

    def test_post_rejected(self):
        self.request("/api/state", (405, 501), method="POST")


if __name__ == "__main__":
    unittest.main()
