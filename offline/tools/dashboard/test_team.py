"""Exercise the real report lock and replacement with a temporary roster."""
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
from itertools import combinations
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Barrier
import unittest
from unittest.mock import patch

if __package__:
    from . import team
else:
    import team


class TeamReports(unittest.TestCase):
    def setUp(self):
        self.report = Path(self.enterContext(TemporaryDirectory())).resolve() / 'agents.json'
        self.enterContext(patch.object(team.refresh, 'ledger', lambda: [{'id': 'QA-05'}]))
        self.output = self.enterContext(patch.object(team, 'print', create=True))
        self.agents = [
            dict(id=f'worker-{i}', state='Idle', estimate=None,
                 area='core', task='ARC-01', work='Previous assignment')
            for i in range(8)
        ]
        self.report.write_text(json.dumps({'agents': self.agents}), encoding='utf8')

    def update(self, agent, state, **kwargs):
        team.update(agent, state, report=self.report, **kwargs)

    def test_concurrent_assignments_keep_every_worker(self):
        start = Barrier(len(self.agents), timeout=10)

        def assign(i):
            start.wait()
            self.update(f'worker-{i}', 'Running', estimate=i * 10, task='QA-05',
                        area='delivery', work=f'Check {i} — résumé')

        with ThreadPoolExecutor(max_workers=len(self.agents)) as pool:
            list(pool.map(assign, range(len(self.agents))))
        report = json.loads(self.report.read_bytes())
        rows = report['agents']
        self.assertEqual(len(rows), len(self.agents))
        self.assertIn(report['observed'], {row['observed'] for row in rows})
        for i, row in enumerate(rows):
            stamp = row['observed']
            self.assertIsNotNone(datetime.fromisoformat(stamp).utcoffset())
            self.assertEqual(row, dict(id=f'worker-{i}', state='Running', estimate=i * 10,
                                       task='QA-05', area='delivery', work=f'Check {i} — résumé',
                                       observed=stamp))
        self.assertFalse(self.report.with_suffix('.lock').exists())
        self.assertEqual([p.name for p in (self.report.parent / '.team').iterdir()], ['agents.lock'])

    def test_process_lock_contention_and_abrupt_exit(self):
        code = """
import os, sys
from pathlib import Path
import team
try:
    with team._writer(Path(sys.argv[1]), timeout=0):
        os._exit(37)
except TimeoutError:
    sys.exit(42)
"""
        def try_child():
            return subprocess.run([sys.executable, '-B', '-c', code, str(self.report)],
                                  cwd=Path(team.__file__).parent, timeout=10).returncode

        before = self.report.read_bytes()
        with team._writer(self.report):
            self.assertEqual(try_child(), 42)
        self.assertEqual(try_child(), 37)
        self.assertEqual(self.report.read_bytes(), before)
        self.update('worker-0', 'Running')
        self.assertEqual(json.loads(self.report.read_bytes())['agents'][0]['state'], 'Running')

    def test_failed_publish_cleans_staging_away_from_report(self):
        out = self.report.parent / 'out' / 'dashboard'
        before = self.report.read_bytes()

        def fail(staged, target):
            self.assertEqual(staged.parent, out)
            self.assertEqual(target, self.report)
            self.assertEqual(json.loads(staged.read_bytes())['agents'][0]['state'], 'Complete')
            raise PermissionError('fixture')

        with patch.object(team, 'REPORT', self.report), patch.object(team.refresh, 'OUT', out):
            with patch.object(Path, 'replace', fail), self.assertRaises(PermissionError):
                self.update('worker-0', 'Complete')
            self.assertEqual(self.report.read_bytes(), before)
            self.assertEqual(list(out.iterdir()), [out / 'agents.lock'])
            self.assertFalse(self.report.with_suffix('.lock').exists())
            self.update('worker-0', 'Complete')

    def test_printed_count_excludes_stale_reports_without_rewriting_state(self):
        self.agents[1].update(state='Running', observed='2026-12-17T15:58:00.000-06:00')
        self.agents[2].update(state='Running', observed='2026-12-17T21:58:00.001+00:00')
        self.agents[3].update(state='Running', observed='2026-12-17T15:57:00.000-06:00')
        self.report.write_text(json.dumps({'agents': self.agents}), encoding='utf8')
        now = datetime.fromisoformat('2026-12-17T16:00:00.000-06:00')
        with patch.object(team, 'datetime', wraps=datetime) as clock:
            clock.now.return_value = now
            self.update('worker-0', 'Running')
        self.output.assert_called_once_with('worker-0', 'Running', 2, 'running')
        self.assertEqual(json.loads(self.report.read_bytes())['agents'][1:], self.agents[1:])

    def test_status_only_keeps_assignment_and_resets_stale_estimates(self):
        for state, supplied, expected in [
            ('Running', 0, 0), ('Running', 75, 75), ('Blocked', None, None),
            ('Complete', 50, 100), ('Idle', None, None),
        ]:
            with self.subTest(state=state, estimate=supplied):
                self.update('worker-0', state, estimate=supplied)
                data = json.loads(self.report.read_bytes())
                self.assertEqual(data['agents'][0], dict(self.agents[0], state=state,
                                                         observed=data['observed'], estimate=expected))
                self.assertEqual(data['agents'][1:], self.agents[1:])

    def test_invalid_or_partial_changes_preserve_report(self):
        assignment = dict(work='Check', task='QA-05', area='delivery')
        cases = [
            dict(agent='missing'), dict(state='Done'), dict(estimate=-1), dict(estimate=101),
            dict(assignment, area='unknown'), dict(assignment, task='QA-99'),
        ]
        for size in (1, 2):
            cases.extend(dict(fields) for fields in combinations(assignment.items(), size))
        before = self.report.read_bytes()
        for change in cases:
            with self.subTest(change=change):
                with self.assertRaises(ValueError):
                    self.update(**dict({'agent': 'worker-0', 'state': 'Running'}, **change))
                self.assertEqual(self.report.read_bytes(), before)
                self.assertFalse(self.report.with_suffix('.lock').exists())

    def test_duplicate_identity_releases_lock_without_selecting_a_row(self):
        before = json.dumps({'agents': self.agents + [self.agents[0]]}).encode()
        self.report.write_bytes(before)
        with self.assertRaises(ValueError):
            self.update('worker-0', 'Complete')
        self.assertEqual(self.report.read_bytes(), before)
        self.assertFalse(self.report.with_suffix('.lock').exists())


if __name__ == '__main__':
    unittest.main()
