# SPDX-License-Identifier: GPL-3.0-only
"""Roster admission and report recovery using isolated files and no sockets."""
from http.client import HTTPMessage
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import refresh
import serve


STAMP = '2026-12-17T16:15:10.115-06:00'
WORKER = dict(id='test-worker_1', area='core', task='QA-05', work='Fixture — résumé',
              state='Running', estimate=None)
ROWS = [{'id': 'QA-05', 'area': 'delivery'}]


class RosterInput(unittest.TestCase):
    def test_multiple_assignments_for_one_task_and_legacy_team_timestamp(self):
        team = dict(observed=STAMP, agents=[
            WORKER,
            dict(WORKER, id='second', state='Complete', estimate=100, observed='2000-01-01T00:00:00Z'),
            dict(WORKER, id='third', state='Blocked', estimate=0, observed=STAMP),
            dict(WORKER, id='fourth', state='Idle', estimate=None),
        ])
        refresh.validate_roster(team, ROWS)
        self.assertNotIn('observed', team['agents'][0])

    def test_shape_and_identity(self):
        for state in [None, [], {}, dict(agents=[WORKER]), dict(observed=STAMP, agents={}),
                      dict(observed=STAMP, agents=[None]), dict(observed=STAMP, agents=[WORKER, WORKER]),
                      dict(observed=STAMP, agents=[WORKER], extra=True)]:
            with self.subTest(state=state), self.assertRaises(ValueError):
                refresh.validate_roster(state, ROWS)
        for key in WORKER:
            agent = WORKER.copy()
            del agent[key]
            with self.subTest(missing=key), self.assertRaises(ValueError):
                refresh.validate_roster(dict(observed=STAMP, agents=[agent]), ROWS)

    def test_fields(self):
        cases = {
            'id': [None, '', 'a' * 65, 'test/worker', ' test'],
            'work': [False, '', '  ', 'x' * 513, 'x\0y', 'x\ny'],
            'area': ['unknown', 'agents', []],
            'task': ['QA-99', 'QA-05 ', {}],
            'state': ['Stale', 'Done', None],
            'estimate': [-1, 101, '50', True, False, 0.0, 1.25, []],
            'unexpected': ['field'],
        }
        for key, values in cases.items():
            for value in values:
                with self.subTest(field=key, value=value), self.assertRaises(ValueError):
                    refresh.validate_roster(dict(observed=STAMP, agents=[{**WORKER, key: value}]), ROWS)

    def test_team_and_worker_timestamps(self):
        for bad in (None, False, 0, '', 'no', '2026-12-17', '2026-12-17T16:15:10',
                    '2026-02-30T05:00:00Z', '2026-12-17T15:00:00+00:80', STAMP + 'Z'):
            with self.subTest(team=bad), self.assertRaises(ValueError):
                refresh.validate_roster(dict(observed=bad, agents=[WORKER]), ROWS)
            with self.subTest(worker=bad), self.assertRaises(ValueError):
                refresh.validate_roster(dict(observed=STAMP, agents=[dict(WORKER, observed=bad)]), ROWS)

    def test_bad_roster_returns_503_and_preserves_last_good_report(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        here = root / 'tools/dashboard'
        here.mkdir(parents=True)
        out = root / 'out/dashboard'
        for module in (refresh, serve):
            self.enterContext(patch.multiple(module, ROOT=root, HERE=here, OUT=out))
        (root / 'docs').mkdir()
        (root / 'docs/matrix.md').write_text('| QA-05 | Test | 1 | None | Test | Open | None |\n')
        (root / 'TODO.md').write_text('# Test\n')
        (root / 'prototypes').mkdir()
        (root / 'prototypes/identity.html').write_text('<symbol id="profile"></symbol>')
        roster = here / 'agents.json'
        good = json.dumps(dict(observed=STAMP, agents=[WORKER])).encode()
        roster.write_bytes(good)
        refresh.main(quiet=True)
        saved = (out / 'state.js').read_bytes()
        report = serve.Report()
        tag, body, _ = report.read()
        server = SimpleNamespace(server_port=49819, report=report)
        request = SimpleNamespace(path='/api/state', headers=HTTPMessage(), server=server, reply=Mock())
        request.headers['Host'] = f'{serve.HOST}:{server.server_port}'
        request.headers['If-None-Match'] = tag
        for raw in (b'{', b'\xff', b'[' * 2000 + b']' * 2000, good + b' ' * refresh.MAX_ROSTER_BYTES,
                    good.replace(b'"estimate": null', b'"estimate": false'),
                    good.replace(b'"agents":', b'"agents": [], "agents":')):
            with self.subTest(size=len(raw)):
                roster.write_bytes(raw)
                request.reply.reset_mock()
                serve.Handler.do_GET(request)
                request.reply.assert_called_once_with(503)
                self.assertEqual((report.tag, report.body), (tag, body))
                with self.assertRaises(ValueError):
                    refresh.main(quiet=True)
                self.assertEqual((out / 'state.js').read_bytes(), saved)
        roster.write_bytes(good.replace(b'null', b'50'))
        request.reply.reset_mock()
        serve.Handler.do_GET(request)
        self.assertEqual(request.reply.call_args.args[0], 200)
        self.assertNotEqual(report.tag, tag)
        self.assertEqual(json.loads(report.body)['team']['agents'][0]['estimate'], 50)


if __name__ == '__main__':
    unittest.main()
