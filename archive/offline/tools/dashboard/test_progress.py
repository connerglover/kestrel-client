"""Java 1.8.9 gameplay and durable notification checks with synthetic data."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import progress
import refresh


def fixture(n, total=100):
    rows = [dict(area='game', status='Verified' if i < n else 'Partial') for i in range(total)]
    return refresh.progress_alerts(rows + [
        dict(area='game', status='Deferred'),
        dict(area='renderer', status='Verified'),
        dict(area='delivery', status='Verified'),
        dict(area='gui', status='Partial'),
    ])


class Milestones(unittest.TestCase):
    def test_gameplay_only(self):
        self.assertEqual(fixture(0, 8), dict(verified=0, total=8, percent=0, next=3, crossed=[]))
        self.assertEqual(fixture(1, 8), dict(verified=1, total=8, percent=12.5, next=15, crossed=[3, 6, 9, 12]))
        self.assertEqual(fixture(2)['crossed'], [])
        self.assertEqual(fixture(3)['crossed'], [3])
        self.assertEqual(fixture(6)['crossed'], [3, 6])
        self.assertEqual(fixture(0, 0)['crossed'], [])
        self.assertIsNone(fixture(0, 0)['next'])
        self.assertEqual(refresh.progress_alerts([dict(area='game', status='Blocked')])['total'], 1)

    def test_rounding_cannot_trigger_early_alert(self):
        almost = fixture(3, 101)
        self.assertEqual(almost['percent'], 3.0)
        self.assertEqual(almost['crossed'], [])

    def test_final_milestone(self):
        complete = fixture(100)
        self.assertEqual(complete['crossed'][-2:], [99, 100])
        self.assertIsNone(complete['next'])

    def test_unsent_thresholds_survive_restarts_and_sent_do_not_repeat(self):
        with tempfile.TemporaryDirectory() as temp, patch.object(refresh, 'OUT', Path(temp).resolve()), patch('builtins.print'):
            self.assertEqual(progress.report(fixture(6)), [3, 6])
            with self.assertRaises(ValueError):
                progress.report(fixture(6), 9)
            self.assertEqual(progress.report(fixture(6), 3), [6])
            self.assertEqual(progress.report(fixture(0)), [])
            self.assertEqual(progress.report(fixture(6)), [6])
            self.assertEqual(progress.report(fixture(6), 6), [])
            self.assertEqual(progress.report(fixture(6)), [])
