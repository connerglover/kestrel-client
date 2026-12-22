# SPDX-License-Identifier: GPL-3.0-only
"""Check optional assignment history without touching the live server or report."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

if __package__:
    from . import refresh
else:
    import refresh


STAMP = '2026-12-17T16:15:10.115-06:00'
EVENT = dict(id='worker', task='QA-05', work='Fixture — résumé',
             state='Running', observed=STAMP, running=1)


class ActivityInput(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory())).resolve()
        self.path = root / 'activity.json'
        self.enterContext(patch.multiple(refresh, ROOT=root, HERE=root, OUT=root))
        (root / 'docs').mkdir()
        (root / 'docs/matrix.md').write_text('| QA-05 | Test | 1 | None | Test | Open | None |\n')
        (root / 'TODO.md').write_text('# Test\n')
        (root / 'prototypes').mkdir()
        (root / 'prototypes/identity.html').write_text('<symbol id="profile"></symbol>')
        agent = dict(EVENT, area='delivery', estimate=None)
        del agent['running']
        self.team = dict(observed=STAMP, agents=[agent])
        (root / 'agents.json').write_text(json.dumps(self.team), encoding='utf8')

    def activity(self):
        data = refresh.snapshot()
        self.assertEqual(data['team'], self.team)
        return data['activity']

    def write(self, events):
        self.path.write_text(json.dumps({'events': events}, ensure_ascii=False), encoding='utf8')

    def test_missing_then_present_and_offline_escaping(self):
        self.assertEqual(self.activity(), [])
        finished = dict(EVENT, state='Complete', running=0, work='Text </script>')
        self.write([EVENT, finished])
        before = self.path.read_bytes()
        self.assertEqual(self.activity(), [finished, EVENT])
        refresh.main(quiet=True)
        script = (self.path.parent / 'state.js').read_text(encoding='ascii')
        self.assertNotIn('<', script)
        saved = json.loads(script.removeprefix('window.kestrelUpdate(').removesuffix(');\n'))
        self.assertEqual(saved['activity'], [finished, EVENT])
        self.assertEqual(self.path.read_bytes(), before)

    def test_history_bound_and_order(self):
        events = [dict(EVENT, work=f'Assignment {i}') for i in range(120)]
        self.write(events)
        self.assertEqual(self.activity(), events[::-1])
        self.write(events + [EVENT])
        self.assertEqual(self.activity(), [])

    def test_writer_can_distinguish_missing_and_corrupt_history(self):
        def strict():
            return refresh.read_activity(self.path, self.team, refresh.ledger(), strict=True)

        with self.assertRaises(FileNotFoundError):
            strict()
        self.write([dict(EVENT, running=True)])
        with self.assertRaises(ValueError):
            strict()
        self.write([EVENT])
        self.assertEqual(strict(), [EVENT])

    def test_invalid_event_cannot_displace_current_report(self):
        for key, bad in [('id', 'unknown'), ('task', 'QA-97'), ('state', 'Stale'),
                         ('work', 'a' * 513), ('work', 'a\nb'), ('work', None),
                         ('running', -1), ('running', 2), ('running', True), ('running', 1.0),
                         ('observed', 'no timezone'), ('extra', 'private field')]:
            with self.subTest(key=key, value=bad):
                self.write([EVENT, {**EVENT, key: bad}])
                self.assertEqual(self.activity(), [])
        for field in EVENT:
            with self.subTest(missing=field):
                self.write([{k: v for k, v in EVENT.items() if k != field}])
                self.assertEqual(self.activity(), [])

    def test_unreadable_or_malformed_input_is_optional(self):
        valid = json.dumps([EVENT]).encode()
        for raw in (b'{', b'\xff', b'[' * 2000, b'[]', b'{"events":null}', b'{"events":[0]}',
                    b'{"events": [], "events":' + valid + b'}',
                    b'{"unexpected":true,"events":' + valid + b'}',
                    b'{"events":' + valid + b'}' + (b' ' * refresh.MAX_ACTIVITY_BYTES)):
            with self.subTest(size=len(raw)):
                self.path.write_bytes(raw)
                self.assertEqual(self.activity(), [])
        self.write([EVENT])
        with patch.object(refresh, 'read_roster', side_effect=[self.team, PermissionError()]):
            self.assertEqual(self.activity(), [])
        self.assertEqual(self.activity(), [EVENT])


if __name__ == '__main__':
    unittest.main()
