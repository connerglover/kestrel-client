# SPDX-License-Identifier: GPL-3.0-only
"""Exercise automatic offline snapshots with temporary reports and no sockets."""
import json
import os
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import refresh
import serve
import team


class OfflineMirrorTests(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory())).resolve()
        here = root / 'tools/dashboard'
        out = root / 'out/dashboard'
        for directory in (here, out, root / 'docs', root / 'prototypes'):
            directory.mkdir(parents=True)
        for module in (refresh, serve):
            self.enterContext(patch.multiple(module, ROOT=root, HERE=here, OUT=out))
        (root / 'docs/matrix.md').write_text('| QA-05 | Test | 1 | None | Test | Open | None |\n')
        (root / 'TODO.md').write_text('# Test\n')
        (root / 'prototypes/identity.html').write_text('<symbol id="profile"></symbol>')
        self.report = here / 'agents.json'
        self.enterContext(patch.object(team, 'REPORT', self.report))
        self.history = out / 'activity.json'
        self.script = out / 'state.js'
        self.event = dict(observed='2026-12-17T15:01:02Z', id='worker', task='QA-05',
                          state='Running', work='Test </script>')
        worker = dict(self.event, area='delivery', estimate=10)
        self.report.write_text(json.dumps(dict(observed=worker['observed'], agents=[worker])))
        self.mirror = serve.OfflineMirror()

    def snapshot(self):
        text = self.script.read_text(encoding='ascii')
        self.assertNotIn('<', text)
        self.assertTrue(text.startswith('window.kestrelUpdate(') and text.endswith(');\n'))
        return json.loads(text.removeprefix('window.kestrelUpdate(').removesuffix(');\n'))

    def test_idle_server_publishes_without_http(self):
        with (patch.object(serve, 'Server') as constructor,
              patch.object(sys, 'argv', ['serve.py', '--port', '41111']),
              patch.object(serve.time, 'monotonic', return_value=0) as clock,
              patch.object(serve.http.client, 'HTTPConnection') as http, patch('builtins.print')):
            server = constructor.return_value.__enter__.return_value
            server.instance = 'fixture'
            stop = serve.stop_path(41111, server.instance)

            def first_timeout():
                self.assertEqual(self.snapshot()['team']['agents'][0]['work'], self.event['work'])
                self.report.write_bytes(self.report.read_bytes().replace(b'"Running"', b'"Complete"'))
                clock.return_value = 2
                server.handle_request.side_effect = second_timeout

            def second_timeout():
                self.assertEqual(self.snapshot()['team']['agents'][0]['state'], 'Complete')
                stop.touch(exist_ok=False)

            server.handle_request.side_effect = first_timeout
            serve.main()
            self.assertEqual(server.handle_request.call_count, 2)
            http.assert_not_called()
            self.assertFalse(stop.exists())

    def test_throttle_dedup_and_missing_output(self):
        self.mirror.tick(0)
        first = self.script.read_bytes()
        original = self.report.stat()
        self.report.write_bytes(self.report.read_bytes().replace(b'"estimate": 10', b'"estimate": 20'))
        os.utime(self.report, ns=(original.st_atime_ns, original.st_mtime_ns))
        self.mirror.tick(1)
        self.assertEqual(self.script.read_bytes(), first)
        self.mirror.tick(2)
        current = self.snapshot()
        self.assertEqual(current['team']['agents'][0]['estimate'], 20)
        with patch.object(Path, 'replace') as replace:
            self.mirror.tick(4)
            replace.assert_not_called()
        self.script.unlink()
        self.mirror.tick(6)
        self.assertEqual(self.snapshot()['team'], current['team'])

    def test_progress_advances_without_assignment_change(self):
        self.mirror.tick(0)
        self.assertEqual(self.snapshot()['progressAlerts']['crossed'], [])
        matrix = refresh.ROOT / 'docs/matrix.md'
        matrix.write_text(matrix.read_text().replace('Open', 'Verified'))
        self.mirror.tick(2)
        self.assertEqual(self.snapshot()['progressAlerts']['crossed'], [])
        matrix.write_text(matrix.read_text() + '| HOST-05 | Game | 2 | None | Test | Verified | Test |\n')
        self.mirror.tick(4)
        self.assertEqual(self.snapshot()['progressAlerts']['crossed'][-1], 100)

    def test_history_only_change_with_unchanged_size_and_timestamp(self):
        self.history.write_text(json.dumps(dict(events=[dict(self.event, running=1)])))
        self.mirror.tick(0)
        self.assertEqual(self.snapshot()['activity'][0]['running'], 1)
        original = self.history.stat()
        self.history.write_bytes(self.history.read_bytes().replace(b'"running": 1', b'"running": 0'))
        os.utime(self.history, ns=(original.st_atime_ns, original.st_mtime_ns))
        self.mirror.tick(2)
        self.assertEqual(self.snapshot()['activity'], [dict(self.event, running=0)])

    def test_busy_writer_defers_publication_until_both_reports_are_ready(self):
        self.mirror.tick(0)
        first = self.script.read_bytes()
        with team._writer(self.report):
            self.report.write_bytes(self.report.read_bytes().replace(b'"Running"', b'"Complete"'))
            self.mirror.tick(2)
            self.assertEqual(self.script.read_bytes(), first)
            finished = dict(self.event, state='Complete', running=0)
            self.history.write_text(json.dumps(dict(events=[finished])))
        self.mirror.tick(4)
        saved = self.snapshot()
        self.assertEqual(saved['team']['agents'][0]['state'], 'Complete')
        self.assertEqual(saved['activity'], [finished])

    def test_invalid_input_and_failed_write_preserve_last_good_then_retry(self):
        self.mirror.tick(0)
        good = self.script.read_bytes()
        updated = self.report.read_bytes().replace(b'"Running"', b'"Complete"')
        self.report.write_bytes(b'{')
        self.mirror.tick(2)
        self.assertEqual(self.script.read_bytes(), good)
        self.report.unlink()
        self.mirror.tick(4)
        self.assertEqual(self.script.read_bytes(), good)
        self.report.write_bytes(updated)
        before = set(self.script.parent.iterdir())
        with patch.object(Path, 'replace', side_effect=PermissionError('fixture')) as replace:
            self.mirror.tick(6)
            replace.assert_called()
        self.assertEqual(self.script.read_bytes(), good)
        self.assertEqual(set(self.script.parent.iterdir()), before)
        self.mirror.tick(8)
        self.assertEqual(self.snapshot()['team']['agents'][0]['state'], 'Complete')


if __name__ == '__main__':
    unittest.main()
