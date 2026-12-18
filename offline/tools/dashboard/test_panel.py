"""Run python -B tools/dashboard/test_panel.py with local Playwright Chromium."""
import json
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import patch

from playwright.sync_api import expect, sync_playwright

if __package__:
    from . import refresh
else:
    import refresh


class Dashboard(unittest.TestCase):
    def setUp(self):
        # Use the actual dashboard files, but keep all writes inside a private copy.
        parent = refresh.ROOT / 'out'
        parent.mkdir(exist_ok=True)
        temp = tempfile.TemporaryDirectory(dir=parent, prefix='test-dashboard-')
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.page_dir = self.root / 'tools/dashboard'
        self.state = self.root / 'out/dashboard/state.js'
        self.matrix = self.root / 'docs/matrix.md'
        self.page_dir.mkdir(parents=True)
        self.matrix.parent.mkdir()
        shutil.copyfile(refresh.ROOT / 'docs/matrix.md', self.matrix)
        shutil.copyfile(refresh.ROOT / 'TODO.md', self.root / 'TODO.md')
        for name in ('index.html', 'panel.js', 'panel.css', 'agents.json'):
            shutil.copyfile(refresh.HERE / name, self.page_dir / name)
        for name in ('reviews', 'renders'):
            shutil.copytree(refresh.HERE / name, self.page_dir / name)
        shutil.copytree(refresh.ROOT / 'prototypes', self.root / 'prototypes')
        paths = patch.multiple(refresh, ROOT=self.root, HERE=self.page_dir, OUT=self.state.parent)
        paths.start()
        self.addCleanup(paths.stop)

    def snapshot(self):
        refresh.main(quiet=True)
        script = self.state.read_text(encoding='ascii')
        self.assertNotIn('<', script)
        return json.loads(script.removeprefix('window.kestrelUpdate(').removesuffix(');\n'))

    def test_snapshot(self):
        first = self.snapshot()
        self.assertEqual(first['workspace'], {'Cargo.toml': False, 'Cargo.lock': False})
        (self.root / 'Cargo.toml').touch()
        (self.root / 'Cargo.lock').mkdir()
        second = self.snapshot()
        self.assertEqual(second['workspace'], {'Cargo.toml': True, 'Cargo.lock': False})
        self.assertEqual(first['rows'], second['rows'])
        self.assertNotEqual(first['generated'], second['generated'])
        saved = self.state.read_bytes()
        with self.matrix.open('a', encoding='utf-8') as matrix:
            matrix.write('\n| QA-01 | Duplicate | 1 | — | — | Open | — |\n')
        with self.assertRaisesRegex(ValueError, 'duplicate ID'):
            refresh.main(quiet=True)
        self.assertEqual(saved, self.state.read_bytes())

    def test_offline_ui(self):
        data = self.snapshot()
        errors = []
        with sync_playwright() as api:
            browser = api.chromium.launch(channel='chromium', headless=True, args=[
                '--disable-background-networking', '--disable-component-update',
                '--host-resolver-rules=MAP * ~NOTFOUND',
            ])
            # File URLs cannot register service workers. Playwright's service worker
            # shim would attempt to access that API in opaque sandboxed previews.
            context = browser.new_context(offline=True)
            context.on('request', lambda req: errors.append(req.url)
                       if not req.url.startswith(('file:', 'data:', 'about:')) else None)
            page = context.new_page()
            page.set_default_timeout(5000)
            page.on('pageerror', lambda exc: errors.append(str(exc)))
            url = (self.page_dir / 'index.html').as_uri()
            page.goto(url)
            expect(page.locator('h1')).to_have_text('Project overview')
            if data['milestone']:
                expect(page.locator('main > .label')).to_have_text(data['milestone'])
            areas = page.locator('nav a').evaluate_all('links => links.map(a => a.hash)')
            self.assertIn('#core', areas)
            for width in (320, 1440):
                page.set_viewport_size({'width': width, 'height': 900})
                for area in areas:
                    page.goto(url + area)
                    expect(page.locator('nav [aria-current]')).to_have_attribute('href', area)
                    self.assertTrue(page.evaluate('() => document.documentElement.scrollWidth <= innerWidth'),
                                    (width, area))
            page.goto(url + '#core')
            flags = page.locator('#workspace')
            expect(flags).to_contain_text('Cargo.toml absent')
            # Simulate edits only in the private fixture. Never infer test success from files.
            for name in ('Cargo.toml', 'Cargo.lock'):
                (self.root / name).touch()
            marker = 'Fixture <b>evidence</b>'
            lines = self.matrix.read_text(encoding='utf-8').splitlines()
            for i, line in enumerate(lines):
                if line.startswith('| QA-01 |'):
                    lines[i] = line.rsplit('|', 2)[0] + ' | ' + marker + ' |'
            self.matrix.write_text('\n'.join(lines), encoding='utf-8')
            self.snapshot()
            page.locator('#refresh').click()
            expect(flags).to_contain_text('Cargo.toml present · Cargo.lock present')
            check = page.locator('.note[href="#QA-01"]')
            expect(check).to_contain_text(marker)
            status = next(row['status'] for row in data['rows'] if row['id'] == 'QA-01')
            expect(check).to_contain_text(status)
            check.click()
            expect(page.locator('.spec')).to_contain_text(marker)
            page.keyboard.press('/')
            page.locator('#query').fill(marker)
            expect(page.locator('#matches a')).to_have_attribute('href', '#QA-01')
            page.locator('#matches a').click()
            expect(page.locator('#finder')).to_be_hidden()
            page.goto(url + '#gui')
            page.locator('[data-review="Expert"]').click()
            expect(page.locator('[data-review="Expert"]')).to_have_attribute('aria-pressed', 'true')
            page.locator('#preview [data-surface="identity"]').click()
            expect(page.locator('iframe')).to_have_attribute('src', '../../prototypes/identity.html')
            page.goto(url + '#renderer')
            for frame in data['renders']['frames']:
                page.get_by_role('button', name=frame['name'], exact=True).click()
                expect(page.locator('.gallery img')).to_have_attribute('src', 'renders/' + frame['file'])
                page.locator('.gallery img').evaluate('image => image.decode()')
            page.goto(url + '#delivery')
            expect(page.locator('.note[href="#QA-01"]')).to_contain_text(marker)
            # An older saved report can be opened before refresh.py runs.
            del data['workspace'], data['milestone']
            host = next(row for row in data['rows'] if row['id'] == 'HOST-01')
            data['rows'].remove(host)
            page.evaluate('saved => window.kestrelUpdate(saved, true)', data)
            expect(flags).to_contain_text('Cargo.toml unreported')
            page.goto(url + '#home')
            card = page.locator('.callout[href="#game"]')
            expect(card).to_contain_text('Authorized native host · Unreported')
            # Put the host last so success cannot depend on ledger order.
            data['team']['agents'] = []
            data['rows'].append(host)
            capture = self.state.parent / 'native-fixture1'
            capture.mkdir()
            shutil.copyfile(self.page_dir / 'renders' / data['renders']['frames'][0]['file'],
                            capture / 'view.png')
            data['native'] = dict(directory=capture.name, ticks=49, wall=5, air=3)
            for row in data['rows']:
                if row['id'] == 'GATE-02':
                    row.update(status='Blocked', evidence='No playable session in this fixture')
                elif row['id'] == 'HOST-09':
                    row.update(status='Deferred', evidence='[Archived fixture](../README.md)')
                elif row['area'] == 'game':
                    row['status'] = {'HOST-02': 'Partial', 'HOST-03': 'Open',
                                     'HOST-04': 'Open'}.get(row['id'], 'Blocked')
            host['evidence'] = 'No authorized provider in this fixture'
            data['progressAlerts'] = refresh.progress_alerts(data['rows'])
            page.evaluate('saved => window.kestrelUpdate(saved, true)', data)
            expect(card).to_contain_text('Authorized native host · Blocked')
            expect(card).to_contain_text('Real gameplay and launcher · Blocked')
            upcoming = page.locator('#list-Next .row code')
            expect(upcoming.first).to_have_text('HOST-02')
            card.click()
            expect(upcoming).to_have_text(['HOST-02', 'HOST-03'])
            expect(page.locator('.progress .fraction')).to_have_text('0 / 8 requirements')
            expect(page.locator('#list-Deferred .row code')).to_have_text('HOST-09')
            expect(page.locator('.note[href="#HOST-01"]')).to_contain_text(host['evidence'])
            history = page.get_by_role('heading', name='Historical checks').locator('..')
            play = page.get_by_role('heading', name='Real gameplay', exact=True).locator('..')
            expect(history).to_contain_text('Archived fixture')
            expect(play).to_contain_text('No playable session in this fixture')
            expect(play).not_to_contain_text('Archived fixture')
            expect(page.locator('.native h2')).to_contain_text('Historical render')
            expect(page.locator('.native')).to_contain_text('no evidence of a playable session')
            host['status'] = 'Partial'
            page.evaluate('saved => window.kestrelUpdate(saved, true)', data)
            expect(upcoming).to_have_text(['HOST-01', 'HOST-02'])
            history.locator('a').click()
            archived = page.locator('.spec').get_by_role('link', name='Archived fixture')
            expect(archived).to_have_attribute('href', '../../docs/../README.md')
            page.goto(url + '#renderer')
            expect(page.locator('.native h2')).to_contain_text('Historical render')
            page.goto(url + '#home')
            expect(upcoming).to_have_text(['HOST-01', 'HOST-02'])
            browser.close()
        self.assertEqual(errors, [])


if __name__ == '__main__':
    unittest.main()
