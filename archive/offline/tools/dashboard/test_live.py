"""Exercise live refresh without writing to real agent reports or touching the visible tab."""
import json
import threading
import unittest
from datetime import datetime
from unittest.mock import patch

from playwright.sync_api import sync_playwright, expect
import serve
import test_panel


class Live(unittest.TestCase):
    def setUp(self):
        test_panel.Dashboard.setUp(self)
        self.enterContext(patch.multiple(serve, ROOT=self.root, HERE=self.page_dir, OUT=self.state.parent))

    def test_show_all_after_completed_team_restarts(self):
        report = self.page_dir / 'agents.json'

        def publish(state):
            stamp = datetime.now().astimezone().isoformat()
            agents = [dict(id=f'worker-{i}', task='QA-05', area='delivery',
                           work=f'Fixture {i}', state=state, observed=stamp,
                           estimate=100 if state == 'Complete' else None) for i in range(20)]
            staged = report.with_suffix('.tmp')
            staged.write_text(json.dumps(dict(observed=stamp, agents=agents)), encoding='utf8')
            staged.replace(report)

        publish('Complete')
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
        root = f'http://{serve.HOST}:{server.server_port}/'
        page.route('**/*', lambda route: route.continue_()
                   if route.request.url.startswith(root) else route.abort())
        page.goto(root + '#agents')
        expect(page.locator('.activity-count')).to_have_text('0 / 20 running')
        complete = page.locator('[data-team="Complete"]')
        complete.click()
        expect(page.locator('.agent[data-state="Complete"]')).to_have_count(20)
        page.locator('.agent').first.focus()

        # Preserve the selection as the live roster changes under it.
        publish('Running')
        expect(page.locator('.activity-count')).to_have_text('20 / 20 running', timeout=7000)
        expect(complete).to_have_attribute('aria-pressed', 'true')
        expect(page.locator('.agent')).to_have_count(0)
        expect(page.locator('#empty-roster')).to_contain_text('No assignments match the Complete filter.')
        show_all = page.get_by_role('button', name='Show all', exact=True)
        expect(show_all).to_be_visible()
        expect(show_all).to_be_focused()
        show_all.click()
        all_agents = page.locator('[data-team="All"]')
        expect(all_agents).to_have_attribute('aria-pressed', 'true')
        expect(all_agents).to_be_focused()
        expect(complete).to_have_attribute('aria-pressed', 'false')
        expect(show_all).to_be_hidden()
        expect(page.locator('.agent[data-state="Running"]')).to_have_count(20)
        self.assertTrue(page.evaluate('() => document.documentElement.scrollWidth <= innerWidth'))

    def test_refresh_recovery_and_preserved_review(self):
        report = self.page_dir / 'agents.json'
        data = json.loads(report.read_bytes())
        # Keep unrelated assignment expiry from redrawing the renderer mid-decode.
        data['agents'] = data['agents'][:1]
        with serve.Server(('127.0.0.1', 0)) as server, sync_playwright() as api:
            thread = threading.Thread(target=server.serve_forever,daemon=True)
            thread.start()
            try:
                browser = api.chromium.launch(executable_path=api.chromium.executable_path,
                    headless=True,args=['--disable-background-networking','--disable-extensions'])
                page = browser.new_page(viewport={'width':390, 'height':820})
                page.set_default_timeout(7000)
                root = f'http://127.0.0.1:{server.server_port}/'
                page.route('**/*',lambda route: route.continue_()
                           if route.request.url.startswith(root) else route.abort())
                page.goto(root)
                status = page.locator('#connection')
                expect(status).to_have_text('Live')
                expect(page.locator('h1')).to_have_text('Project overview')
                for width in (320,390,800,1440):
                    page.set_viewport_size({'width':width,'height':820})
                    assert page.evaluate('()=>document.documentElement.scrollWidth<=innerWidth')
                page.goto(root+'#gui')
                page.locator('[data-review="Expert"]').click()
                page.locator('#list-Verified summary').click()
                iframe = page.locator('#preview iframe')
                expect(iframe).to_be_visible()
                original = iframe.element_handle().content_frame()
                self.assertIsNotNone(original)
                report.write_text('{',encoding='utf8')
                expect(status).to_have_text('Retrying',timeout=7000)
                expect(page.locator('h1')).to_have_text('GUI & HUD')
                data['agents'][0].update(state='Running',area='gui',task='KSS-01',observed=datetime.now().astimezone().isoformat(),
                                          work='Changed assignment fixture', estimate=None)
                report.write_text(json.dumps(data),encoding='utf8')
                expect(status).to_have_text('Live',timeout=7000)
                expect(page.locator('#list-Running')).to_contain_text('Changed assignment fixture')
                self.assertFalse(original.is_detached())
                self.assertTrue(page.locator('#list-Verified').evaluate('n=>n.open'))
                page.goto(root+'#renderer')
                image = page.locator('.gallery img')
                expect(image).to_be_visible()
                dimensions = image.evaluate('''async im => {
                    await im.decode()
                    return [im.naturalWidth, im.naturalHeight]
                }''')
                self.assertEqual(dimensions, [1280, 720])

                page.goto(root+'#agents')
                history = page.locator('#recent-activity')
                history.locator('summary').click()
                expect(history).to_contain_text('No recorded assignment changes.')
                # Only history changes. The current assignment stays active.
                event = dict(id=data['agents'][0]['id'], task='QA-05', work='Check <b>fixture</b>')
                events = [
                    dict(event, observed='2026-12-17T14:03:00Z', state='Running', running=1),
                    dict(event, observed='2026-12-17T14:04:00Z', state='Complete', running=0),
                ]
                self.state.parent.mkdir(parents=True, exist_ok=True)
                (self.state.parent/'activity.json').write_text(json.dumps({'events': events}), encoding='utf8')
                items = history.locator('li')
                expect(items).to_have_count(2, timeout=7000)
                expect(items.first).to_be_visible()
                expect(items.first).to_contain_text('Finished')
                expect(items.first).to_contain_text(event['work'])
                expect(items.first).to_contain_text('0 running')
                expect(items.first.locator('time')).to_have_attribute('datetime', events[1]['observed'])
                expect(items.last).to_contain_text('Started')
                expect(items.last).to_contain_text('1 running')
                expect(page.locator('.agent[data-state="Running"]').filter(
                    has_text='Changed assignment fixture')).to_have_count(1)
                page.set_viewport_size({'width':320, 'height':820})
                self.assertTrue(page.evaluate('()=>document.documentElement.scrollWidth<=innerWidth'))
                browser.close()
            finally:
                server.shutdown()
                thread.join(5)


if __name__ == '__main__':
    unittest.main()
