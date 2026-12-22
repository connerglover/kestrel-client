# SPDX-License-Identifier: GPL-3.0-only
"""Exercise 1.8.9 gameplay alerts on a synthetic ledger in an isolated browser profile."""
from datetime import datetime
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import threading
import unittest
from unittest.mock import patch

from playwright.sync_api import expect, sync_playwright

import refresh
import serve


class ProgressLive(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory())).resolve()
        self.matrix = root / 'docs/matrix.md'
        self.matrix.parent.mkdir()
        self.roster = root / 'agents.json'
        (root / 'TODO.md').write_text('# Synthetic progress\n', encoding='utf8')
        (root / 'prototypes').mkdir()
        (root / 'prototypes/identity.html').write_text('<symbol id="profile"></symbol>', encoding='utf8')
        # Serve the actual dashboard UI, but never read the owner's reports.
        ui = {path: serve.PUBLIC[path] for path in ('/', '/panel.js', '/panel.css')}
        self.enterContext(patch.dict(serve.PUBLIC, ui, clear=True))
        for module in (refresh, serve):
            self.enterContext(patch.multiple(module, ROOT=root, HERE=root, OUT=root / 'out'))
        self.progress(0)
        self.assignment('Idle')
        server = self.enterContext(serve.Server((serve.HOST, 0)))
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(thread.join, 5)
        self.addCleanup(server.shutdown)
        self.url = f'http://{serve.HOST}:{server.server_port}/'
        api = self.enterContext(sync_playwright())
        browser = api.chromium.launch(executable_path=api.chromium.executable_path,
            headless=True, args=['--disable-background-networking', '--disable-extensions'])
        self.addCleanup(browser.close)
        self.page = browser.new_page(viewport={'width': 320, 'height': 820})
        self.page.set_default_timeout(7000)
        self.page.route('**/*', lambda route: route.continue_()
                        if route.request.url.startswith(self.url) else route.abort())

    def progress(self, verified, qa=0):
        temp = self.matrix.with_suffix('.tmp')
        lines = ['| HOST-101 | Future gameplay | Later | None | Test | Deferred | None |\n']
        for area, total, accepted in [('HOST', 100, verified), ('QA', 20, qa)]:
            for i in range(1, total + 1):
                status = 'Verified' if i <= accepted else 'Open'
                lines.append(f'| {area}-{i:02} | Fixture {i} | 2 | None | Test | {status} | None |\n')
        temp.write_text(''.join(lines), encoding='utf8')
        temp.replace(self.matrix)

    def assignment(self, state):
        agent = dict(id='fixture', task='QA-20', area='delivery', work='Browser regression',
                     state=state, estimate=100 if state == 'Complete' else None)
        temp = self.roster.with_suffix('.tmp')
        temp.write_text(json.dumps(dict(observed=datetime.now().astimezone().isoformat(),
                                       agents=[agent])), encoding='utf8')
        temp.replace(self.roster)

    def test_gameplay_alerts_across_polls_reload_and_regression(self):
        page = self.page
        errors = []
        page.on('pageerror', lambda error: errors.append(str(error)))
        with page.expect_response(self.url + 'api/state') as initial:
            page.goto(self.url)
        payload = initial.value.json()['progressAlerts']
        for key, value in dict(verified=0, total=100, percent=0, next=3, crossed=[]).items():
            self.assertEqual(payload[key], value, key)
        alert = page.locator('#progress-alert')
        message = page.locator('#progress-message')
        dismiss = page.get_by_role('button', name='Dismiss progress notification')
        upcoming = page.locator('#next-progress')
        verified = page.locator('.progress .fraction b')
        expect(verified).to_have_text('0')
        expect(upcoming).to_have_count(0)
        expect(alert).to_be_hidden()

        def update(count, qa=0, *, overview=False):
            self.progress(count, qa)
            page.locator('#refresh').click()
            expect(verified).to_have_text(str(count + qa if overview else count), timeout=7000)

        # A jump in overall completion alone must not notify.
        update(0, 12, overview=True)
        expect(alert).to_be_hidden()
        page.goto(self.url + '#game')
        expect(upcoming).to_have_text('Next 1.8.9 gameplay notification at 3%')
        update(2, 12)
        expect(alert).to_be_hidden()
        page.goto(self.url + '#home')
        expect(verified).to_have_text('14')
        expect(upcoming).to_have_count(0)
        expect(alert).to_be_hidden()
        # A gameplay crossing still notifies on other pages without stealing focus.
        page.locator('#search').focus()
        self.progress(3, 12)
        expect(message).to_contain_text('1.8.9 gameplay reached 3%', timeout=7000)
        expect(alert).to_be_visible()
        expect(message).to_have_attribute('role', 'status')
        expect(message).to_have_attribute('aria-live', 'polite')
        expect(message).to_contain_text('3 of 100')
        expect(page.locator('#search')).to_be_focused()
        expect(upcoming).to_have_count(0)
        self.assertTrue(page.evaluate('() => document.documentElement.scrollWidth <= innerWidth'))
        # Roster and QA changes should neither remove nor re-announce the message.
        message.evaluate('''node => {
            window.repeatAnnouncements = 0
            new MutationObserver(() => window.repeatAnnouncements++).observe(node,
                {childList:true, subtree:true, characterData:true})
        }''')
        self.assignment('Complete')
        page.locator('#refresh').click()
        expect(page.locator('.callout[href="#agents"]')).to_contain_text('1 finished', timeout=7000)
        update(3, 20, overview=True)
        expect(message).to_be_visible()
        expect(message).to_contain_text('3 of 100')
        self.assertEqual(page.evaluate('() => window.repeatAnnouncements'), 0)
        dismiss.click()
        expect(alert).to_be_hidden()
        page.goto(self.url + '#game')
        expect(upcoming).to_have_text('Next 1.8.9 gameplay notification at 6%')
        page.reload()
        expect(upcoming).to_have_text('Next 1.8.9 gameplay notification at 6%')
        expect(alert).to_be_hidden()

        update(0)
        expect(alert).to_be_hidden()
        expect(upcoming).to_contain_text('at 6%')
        update(3)
        expect(alert).to_be_hidden()
        update(6)
        expect(message).to_be_visible()
        expect(message).to_contain_text('gameplay reached 6%')
        expect(message).not_to_contain_text('3%')
        expect(upcoming).to_contain_text('at 9%')
        # Two thresholds between polls should produce a single combined alert.
        dismiss.click()
        update(12)
        expect(message).to_contain_text('9%, 12%')
        expect(message).not_to_contain_text('6%')
        expect(upcoming).to_contain_text('at 15%')
        update(99)
        expect(upcoming).to_contain_text('at 100%')
        update(100)
        expect(message).to_contain_text('gameplay reached 100%')
        expect(upcoming).to_have_count(0)
        dismiss.click()
        update(99)
        expect(alert).to_be_hidden()
        expect(upcoming).to_have_count(0)
        self.assertEqual(errors, [])


if __name__ == '__main__':
    unittest.main()
