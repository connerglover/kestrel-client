"""Read-only, loopback-only Kestrel development dashboard."""
import argparse
from hashlib import sha256
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import sys
from threading import Lock
import time

import refresh

HOST = '127.0.0.1'
ROOT, HERE, OUT = refresh.ROOT, refresh.HERE, refresh.OUT
PUBLIC = {'/': HERE / 'index.html'}
for prefix in ('/', '/tools/dashboard/'):
    for name in ('index.html', 'panel.css', 'panel.js', 'renders/dawn.png',
                 'renders/dusk.png', 'renders/night.png'):
        PUBLIC[prefix + name] = HERE / name
for name in ('hud', 'identity', 'launcher'):
    PUBLIC[f'/prototypes/{name}.html'] = ROOT / 'prototypes' / (name + '.html')
for name in ('README', 'AGENTS', 'Kestrel-Goal', 'TODO', 'docs/matrix', 'docs/design',
             'docs/research', 'docs/benchmarks', 'docs/clients', 'docs/dependencies',
             'docs/fabulously-optimized', 'docs/native', 'docs/rendering', 'docs/security',
             'docs/branding', 'docs/philosophy', 'docs/display-sdk', 'docs/host-checks',
             'docs/profiles', 'docs/notice-gaps'):
    PUBLIC['/' + name + '.md'] = ROOT / (name + '.md')
MIME = {'.js':'text/javascript', '.css':'text/css', '.html':'text/html',
        '.md':'text/plain', '.csv':'text/csv', '.png':'image/png'}


class OfflineMirror:
    """Keep file-mode clients current even while there are no HTTP requests."""
    def __init__(self):
        self.next_check = 0
        self.previous = None

    def tick(self, now):
        if now < self.next_check:
            return
        self.next_check = now + 2
        try:
            self.previous = refresh.save_offline(self.previous, timeout=0)
        except (OSError, ValueError, KeyError, TypeError, IndexError, AttributeError, RecursionError):
            # Retain the previous snapshot and retry independently of the live API.
            return


class Report:
    def __init__(self):
        self.lock = Lock()
        self.tag = None

    def read(self):
        # The snapshot validates the current files, including captures that were
        # missing last poll. Equal file sizes and mtimes do not imply equal bytes.
        with self.lock:
            data = refresh.snapshot()
            stable = {k:v for k,v in data.items() if k != 'generated'}
            digest = sha256(json.dumps(stable,sort_keys=True,allow_nan=False).encode())
            tag = '"' + digest.hexdigest() + '"'
            if tag != self.tag:
                self.body = json.dumps(data,ensure_ascii=True,allow_nan=False).encode()
                self.native = data.get('native')
                self.tag = tag
            return self.tag, self.body, self.native


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, code, body=b'', mime='text/plain', etag=None):
        self.send_response(code)
        for name, value in [('Cache-Control','no-store'), ('Referrer-Policy','no-referrer'),
                            ('X-Content-Type-Options','nosniff'),
                            ('Cross-Origin-Resource-Policy','same-origin'),
                            ('Content-Security-Policy',"frame-ancestors 'self'")]:
            self.send_header(name,value)
        if etag:
            self.send_header('ETag',etag)
        if self.command == 'HEAD' and self.path == '/' and code != 403:
            self.send_header('X-Kestrel-Instance',self.server.instance)
        if code != 304:
            self.send_header('Content-Type',mime if mime=='image/png' else mime+'; charset=utf-8')
            self.send_header('Content-Length',str(len(body)))
        if mime == 'text/csv':
            self.send_header('Content-Disposition','attachment; filename="ticks.csv"')
        self.end_headers()
        if self.command != 'HEAD':
            self.wfile.write(body)

    def do_GET(self):
        authority = f'{HOST}:{self.server.server_port}'
        if (self.headers.get_all('Host') != [authority] or
            self.headers.get_all('Origin',[]) not in ([],['http://'+authority]) or
            (self.headers.get('Sec-Fetch-Site') in ('cross-site','same-site')
             and self.headers.get('Sec-Fetch-Mode') != 'navigate')):
            return self.reply(403)
        route = self.path.partition('?')[0]
        try:
            if route == '/api/state':
                tag, body, _ = self.server.report.read()
                if self.headers.get('If-None-Match') == tag:
                    return self.reply(304,etag=tag)
                return self.reply(200,body,'application/json',tag)
            path = PUBLIC.get(route)
            expected = None
            if route.startswith('/out/dashboard/'):
                _, _, native = self.server.report.read()
                if native:
                    for name,key in [('view.png','image'),('ticks.csv','trace')]:
                        if route == f"/out/dashboard/{native['directory']}/{name}":
                            path = OUT / native['directory'] / name
                            expected = native[key]
            if not path or not path.is_file() or path.resolve() != path or path.stat().st_size > 4*1024*1024:
                return self.reply(404)
            blob = path.read_bytes()
            if expected and sha256(blob).hexdigest() != expected:
                return self.reply(404)
            return self.reply(200,blob,MIME[path.suffix])
        except (BrokenPipeError,ConnectionResetError):
            return
        except (OSError, ValueError, KeyError, TypeError, IndexError, AttributeError, RecursionError):
            return self.reply(503)

    do_HEAD = do_GET


class Server(ThreadingHTTPServer):
    allow_reuse_address = os.name != 'nt'

    def __init__(self, address):
        if address[0] != HOST:
            raise ValueError('Only loopback is supported')
        self.instance = secrets.token_hex(16)
        self.report = Report()
        super().__init__(address, Handler)

    def get_request(self):
        sock, peer = super().get_request()
        sock.settimeout(6)
        return sock, peer


def instance(port):
    """Identify this run without parsing reports or exposing an HTTP stop route."""
    conn = http.client.HTTPConnection(HOST,port,timeout=1)
    try:
        conn.request('HEAD','/')
        r=conn.getresponse()
        token=r.getheader('X-Kestrel-Instance','')
        if re.fullmatch('[0-9a-f]{32}',token):
            return token
        # One-time compatibility with a running pre-instance dashboard.
        conn.close()
        conn.request('GET','/api/state')
        r=conn.getresponse()
        if r.status==200 and {'team','rows','milestone','renders'} <= json.loads(r.read(2**20)).keys():
            return 'legacy'
    except (OSError,http.client.HTTPException,ValueError,AttributeError,RecursionError):
        return None
    finally:
        conn.close()


def stop_path(port, token):
    suffix = '' if token == 'legacy' else '-' + token
    return OUT / f'stop-{port}{suffix}'


def start_background(port):
    opts = dict(creationflags=subprocess.CREATE_NEW_PROCESS_GROUP | subprocess.CREATE_NO_WINDOW) if os.name=='nt' else dict(start_new_session=True)
    proc=subprocess.Popen([sys.executable,'-B',str(Path(__file__).resolve()),'--port',str(port)],
        cwd=ROOT,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,**opts)
    try:
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            time.sleep(.15)
            if proc.poll() is not None:
                raise SystemExit('Server exited. Check port availability.')
            if instance(port) and proc.poll() is None:
                return proc.pid
        raise SystemExit('Server not responding.')
    except BaseException:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=2)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        raise


def main():
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument('--port',type=int,default=49819)
    mode=args.add_mutually_exclusive_group()
    mode.add_argument('--background',action='store_true')
    mode.add_argument('--stop',action='store_true')
    opt=args.parse_args()
    if not 1024 <= opt.port <= 65535:
        args.error('Choose a port between 1024 and 65535')
    url=f'http://{HOST}:{opt.port}/'
    OUT.mkdir(exist_ok=True,parents=True)
    if OUT.resolve()!=OUT:
        raise RuntimeError('Redirected output directory')
    if opt.stop:
        token = instance(opt.port)
        if token is None:
            return
        stop = stop_path(opt.port,token)
        try:
            stop.touch(exist_ok=False)
        except FileExistsError:
            pass
        deadline = time.monotonic() + 5
        while stop.exists():
            if time.monotonic() >= deadline:
                raise SystemExit('Server did not confirm shutdown.')
            time.sleep(.05)
        return
    if opt.background:
        if not instance(opt.port):
            print('Started dashboard PID',start_background(opt.port))
        print(url)
        return
    with Server((HOST,opt.port)) as server:
        stop = stop_path(opt.port,server.instance)
        server.timeout=.5
        mirror = OfflineMirror()
        print(url,flush=True)
        while not stop.exists():
            mirror.tick(time.monotonic())
            server.handle_request()
    # Acknowledge only after the listening socket has closed.
    stop.unlink(missing_ok=True)


if __name__ == '__main__':
    main()
