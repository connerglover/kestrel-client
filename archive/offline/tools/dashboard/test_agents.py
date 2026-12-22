# SPDX-License-Identifier: GPL-3.0-only
"""Verify the live roster on a private loopback server with headless Chromium."""
import json
import threading
import unittest
from datetime import datetime, timedelta, timezone

from playwright.sync_api import expect, sync_playwright

import serve
import team
import test_live


class Agents(unittest.TestCase):
    def setUp(self):
        test_live.Live.setUp(self)
        self.report = self.page_dir / 'agents.json'
        old = '2000-01-01T00:00:00Z'
        rows = [
            dict(id='reviewer', task='QA-05', area='delivery', work='Live browser check',
                 state='Idle', estimate=None, observed=old),
            dict(id='historical', task='QA-06', area='delivery', work='Old assignment',
                 state='Running', estimate=None, observed=old),
        ]
        self.report.write_text(json.dumps(dict(observed=old, agents=rows)), encoding='utf8')

    def test_live_roster(self):
        server = self.enterContext(serve.Server((serve.HOST, 0)))
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(thread.join, 5)
        self.addCleanup(server.shutdown)
        api = self.enterContext(sync_playwright())
        browser = api.chromium.launch(executable_path=api.chromium.executable_path,
            headless=True, args=['--disable-background-networking', '--disable-extensions'])
        self.addCleanup(browser.close)
        page = browser.new_page(viewport={'width': 320, 'height': 820})
        page.set_default_timeout(7000)
        root = f'http://{serve.HOST}:{server.server_port}/'
        page.route('**/*', lambda route: route.continue_()
                   if route.request.url.startswith(root) else route.abort())
        errors = []
        page.on('pageerror', lambda error: errors.append(str(error)))
        page.goto(root)
        expect(page.locator('#connection')).to_have_text('Live')
        document = page.locator('html').element_handle()
        menu = page.locator('#menu')
        sidebar = page.locator('nav a[href="#agents"]')
        menu.click()
        expect(sidebar.locator('small')).to_have_text('0')
        sidebar.click()
        expect(menu).to_have_attribute('aria-expanded', 'false')
        expect(page.locator('.agent[data-state="Stale"]')).to_contain_text('historical')

        for state in ('Running', 'Complete', 'Blocked', 'Idle'):
            with self.subTest(state=state):
                team.update('reviewer', state, report=self.report)
                count = '1' if state == 'Running' else '0'
                expect(page.locator(f'.agent[data-state="{state}"]')).to_contain_text(
                    'Live browser check', timeout=7000)
                expect(page.locator('.activity-count')).to_have_text(f'{count} / 2 running')
                self.assertTrue(document.evaluate('node => node === document.documentElement'))
                menu.click()
                expect(sidebar.locator('small')).to_be_visible()
                expect(sidebar.locator('small')).to_have_text(count)
                menu.click()
                page.locator(f'[data-team="{state}"]').click()
                expect(page.locator('.agent')).to_have_count(1)
                expect(page.locator('.agent')).to_have_attribute('href', '#QA-05')
                self.assertTrue(page.evaluate('() => document.documentElement.scrollWidth <= innerWidth'))
                page.locator('[data-team="All"]').click()
                expect(page.locator('.agent')).to_have_count(2)

        # An unchanged report still has to age out. Shift only the page clock.
        team.update('reviewer', 'Running', report=self.report)
        expect(page.locator('.activity-count')).to_have_text('1 / 2 running', timeout=7000)
        with page.expect_response(lambda r: r.url == root + 'api/state' and r.status == 304):
            page.clock.set_fixed_time(datetime.now(timezone.utc) + timedelta(minutes=3))
        expect(page.locator('.activity-status')).to_have_text('2 stale')
        expect(page.locator('.activity-count')).to_have_text('0 / 2 running')
        expect(sidebar.locator('small')).to_have_text('0')
        page.locator('[data-team="Stale"]').click()
        expect(page.locator('.agent[data-state="Stale"]')).to_have_count(2)
        self.assertTrue(document.evaluate('node => node === document.documentElement'))
        self.assertEqual(errors, [])


if __name__ == '__main__':
    unittest.main()
