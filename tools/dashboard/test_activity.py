"""Only temporary reports may generate activity during tests."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Barrier, Event
import time
from types import SimpleNamespace
import unittest
from unittest.mock import patch

if __package__:
    from . import team
else:
    import team


class ActivityHistory(unittest.TestCase):
    def setUp(self):
        base = Path(self.enterContext(TemporaryDirectory())).resolve()
        self.report = base / 'agents.json'
        self.history = base / 'out' / 'dashboard' / 'activity.json'
        (base / 'prototypes').mkdir()
        (base / 'prototypes/identity.html').write_text('<symbol id="profile"></symbol>')
        (base / 'TODO.md').write_text('# Test')
        self.enterContext(patch.object(team, 'REPORT', self.report))
        self.enterContext(patch.object(team.refresh, 'ROOT', base))
        self.enterContext(patch.object(team.refresh, 'HERE', base))
        self.enterContext(patch.object(team.refresh, 'OUT', self.history.parent))
        self.enterContext(patch.object(team.refresh, 'ledger', lambda: [{'id': 'QA-05', 'status': 'Partial'}]))
        self.output = self.enterContext(patch.object(team, 'print', create=True))
        agents = [dict(id=str(i), state='Idle', task='QA-05', work=f'Check {i}',
                       area='delivery', estimate=None) for i in range(8)]
        agents[7].update(state='Running', observed='2000-01-01T00:00:00.000+00:00')
        self.report.write_text(json.dumps({'agents': agents}), encoding='utf8')

    def update(self, state, worker='0', **kwargs):
        team.update(worker, state, report=self.report, **kwargs)

    def events(self):
        return json.loads(self.history.read_bytes())['events']

    def test_first_writer_between_unlocked_reads_retries_both(self):
        initial = json.loads(self.report.read_bytes())
        initial['observed'] = '2000-01-01T00:00:00.000+00:00'
        self.report.write_text(json.dumps(initial), encoding='utf8')
        read = team.refresh.read_activity
        first = True

        def interleave(*args, **kwargs):
            nonlocal first
            if first:
                first = False
                self.update('Running')
            return read(*args, **kwargs)

        with patch.object(team.refresh, 'read_activity', interleave):
            snapshot = team.refresh.snapshot()
        self.assertEqual(snapshot['team']['agents'][0]['state'], 'Running')
        self.assertEqual(snapshot['team']['observed'], snapshot['activity'][0]['observed'])

    def test_snapshot_waits_between_roster_and_history_replacements(self):
        self.update('Running')
        published, resume, contended = Event(), Event(), Event()
        publish = team._publish

        def pause_after_roster(path, directory, data):
            publish(path, directory, data)
            if path == self.report:
                published.set()
                self.assertTrue(resume.wait(5))

        def backoff(seconds):
            contended.set()
            time.sleep(seconds)

        clock = SimpleNamespace(monotonic=time.monotonic, sleep=backoff)
        with patch.object(team, '_publish', pause_after_roster), patch.object(team, 'time', clock):
            with ThreadPoolExecutor(max_workers=2) as pool:
                write = pool.submit(self.update, 'Complete')
                try:
                    self.assertTrue(published.wait(5))
                    read = pool.submit(team.refresh.snapshot)
                    self.assertTrue(contended.wait(5))
                    self.assertFalse(read.done())
                finally:
                    resume.set()
                write.result(timeout=5)
                snapshot = read.result(timeout=5)
        self.assertEqual(snapshot['team']['agents'][0]['state'], 'Complete')
        self.assertEqual(snapshot['activity'][0]['state'], 'Complete')
        self.assertEqual(snapshot['team']['observed'], snapshot['activity'][0]['observed'])

    def test_busy_snapshot_times_out_without_unlocked_fallback(self):
        self.update('Running')
        clock = SimpleNamespace(monotonic=iter([0, 2]).__next__)
        with team._writer(self.report), patch.object(team, 'time', clock):
            with self.assertRaises(TimeoutError):
                team.refresh.snapshot()
        self.assertEqual(team.refresh.snapshot()['activity'][0]['state'], 'Running')

    def test_only_observed_transitions(self):
        self.update('Idle')
        self.assertFalse(self.history.exists())
        self.update('Running')
        first = self.history.read_bytes()
        stamp = json.loads(self.report.read_bytes())['observed']
        self.assertEqual(self.events(), [dict(observed=stamp, id='0', work='Check 0',
                                              task='QA-05', state='Running', running=1)])
        self.update('Running', estimate=90)
        self.update('Running', work='Check 0', task='QA-05', area='delivery')
        self.assertEqual(first, self.history.read_bytes())
        self.update('Running', work='Run café check', task='QA-05', area='delivery')
        self.update('Complete')
        self.assertEqual([e['running'] for e in self.events()], [1, 1, 0])
        self.assertEqual(self.events()[1]['work'], 'Run café check')
        self.assertEqual(self.events()[2]['state'], 'Complete')

    def test_serialized_records_from_concurrent_workers(self):
        start = Barrier(8, timeout=10)

        def assign(i):
            start.wait()
            self.update('Running', str(i), task='QA-05', work=f'New {i}', area='delivery')

        with ThreadPoolExecutor(max_workers=8) as pool:
            list(pool.map(assign, range(8)))
        events = self.events()
        self.assertEqual([e['running'] for e in events], list(range(1, 9)))
        self.assertEqual({e['id'] for e in events}, set('01234567'))
        self.assertEqual(events[-1]['observed'], json.loads(self.report.read_bytes())['observed'])

    def test_retains_latest_120_in_commit_order(self):
        for i in range(122):
            self.update('Running', task='QA-05', work=f'{i:03}' + '🪶' * 509, area='delivery')
        self.assertEqual([int(e['work'][:3]) for e in self.events()], list(range(2, 122)))
        self.assertLess(self.history.stat().st_size, 512 * 1024)

    def test_uncommitted_or_invalid_updates_cannot_emit_events(self):
        with self.assertRaises(ValueError):
            self.update('Running', task='QA-05', work='x' * 513, area='delivery')
        with patch.object(Path, 'replace', side_effect=PermissionError), self.assertRaises(PermissionError):
            self.update('Running')
        self.assertFalse(self.history.exists())

    def test_failed_history_replace_keeps_last_valid_file(self):
        self.update('Running')
        before = self.history.read_bytes()
        replace = Path.replace

        def reject_history(staged, target):
            if target == self.history:
                self.assertEqual(staged.parent, self.history.parent)
                self.assertEqual(json.loads(staged.read_bytes())['events'][-1]['state'], 'Blocked')
                raise PermissionError('fixture')
            return replace(staged, target)

        with patch.object(Path, 'replace', reject_history):
            self.update('Blocked')
        self.assertEqual(before, self.history.read_bytes())
        self.assertEqual(json.loads(self.report.read_bytes())['agents'][0]['state'], 'Blocked')
        self.assertEqual({p.name for p in self.history.parent.iterdir()}, {'agents.lock', 'activity.json'})
        self.update('Blocked')
        self.assertEqual(before, self.history.read_bytes())  # no backfill on heartbeat

    def test_damaged_history_preserved_and_roster_still_updates(self):
        self.history.parent.mkdir(parents=True)
        for damaged in (b'{', b'x' * (512 * 1024 + 1)):
            self.history.write_bytes(damaged)
            self.output.reset_mock()
            self.update('Running', work=f'Recover {len(damaged)}', task='QA-05', area='delivery')
            self.assertEqual(self.history.read_bytes(), damaged)
            self.assertEqual(self.output.call_count, 2)
            row = json.loads(self.report.read_bytes())['agents'][0]
            self.assertEqual(row['work'], f'Recover {len(damaged)}')


if __name__ == '__main__':
    unittest.main()
