"""Record a worker's direct assignment report. No inference from file activity."""
import argparse
from contextlib import contextmanager
from datetime import datetime, timedelta
import errno
import json
import os
from pathlib import Path
import sys
import tempfile
import time

if os.name == 'nt':
    import msvcrt
else:
    import fcntl

if __package__:
    from . import refresh
else:
    import refresh

REPORT = Path(__file__).with_name('agents.json').resolve()


@contextmanager
def _writer(report, timeout=5):
    """Keep a stable lock file. Closing the descriptor drops the OS lock even on exit."""
    directory = refresh.OUT if report == REPORT else report.parent / '.team'
    directory.mkdir(parents=True, exist_ok=True)
    if directory.stat().st_dev != report.parent.stat().st_dev:
        raise OSError('Report staging must be on the same volume as the roster')
    # Never delete this file. Opening a new inode while another writer still has
    # the previous one locked would permit two concurrent read/modify/write cycles.
    with (directory / 'agents.lock').open('a+b') as lock:
        deadline = time.monotonic() + timeout
        while True:
            try:
                if os.name == 'nt':
                    lock.seek(0)
                    msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
                else:
                    fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except OSError as exc:
                if exc.errno not in (errno.EACCES, errno.EAGAIN, errno.EDEADLK):
                    raise
                if time.monotonic() >= deadline:
                    raise TimeoutError('Concurrent agent report') from exc
                time.sleep(0.025)
        yield directory


def _publish(report, directory, data):
    out = tempfile.NamedTemporaryFile('w', encoding='utf8', dir=directory, delete=False)
    staged = Path(out.name)
    try:
        with out:
            json.dump(data, out, indent=2, ensure_ascii=False)
            out.write('\n')
        staged.replace(report)
    finally:
        staged.unlink(missing_ok=True)


def _running_count(data):
    """Match panel.js at the snapshot time without writing inferred states."""
    now = datetime.fromisoformat(data['observed'])
    count = 0
    for row in data['agents']:
        if row['state'] != 'Running':
            continue
        try:
            observed = datetime.fromisoformat(row.get('observed', data['observed']))
            if now - observed < timedelta(seconds=120):
                count += 1
        except (TypeError, ValueError):
            continue
    return count


def _record_event(directory, data, row, running):
    """Append in commit order while holding the roster lock. Never seed history."""
    path = directory / 'activity.json'
    rows = refresh.ledger()
    try:
        events = refresh.read_activity(path, data, rows, strict=True)
        events.reverse()
    except FileNotFoundError:
        events = []
    event = {key: row[key] for key in ('observed', 'id', 'work', 'task', 'state')}
    events.append(dict(event, running=running))
    _publish(path, directory, {'events': events[-refresh.MAX_ACTIVITY_EVENTS:]})


def update(agent, state, *, estimate=None, work=None, task=None, area=None, report=REPORT):
    if state not in ('Running','Complete','Blocked','Idle'):
        raise ValueError('Invalid status')
    if estimate is not None and (type(estimate) is not int or not 0 <= estimate <= 100):
        raise ValueError('Invalid estimate')
    if (work, task, area) != (None, None, None) and not all((work, task, area)):
        raise ValueError('Supply work, task and area together')
    if work is not None and (not isinstance(work, str) or len(work) > 512
                             or not work.strip() or not work.isprintable()):
        raise ValueError('Invalid assignment description')
    if task and task not in {row['id'] for row in refresh.ledger()}:
        raise ValueError('Unknown task')
    if area and area not in ('game','renderer','gui','launcher','core','plugins','security','bench','research','delivery'):
        raise ValueError('Unknown area')
    report = Path(report).resolve()
    with _writer(report) as directory:
        data=json.loads(report.read_bytes())
        matches=[a for a in data['agents'] if a['id']==agent]
        if len(matches)!=1:
            raise ValueError('Unknown worker')
        row=matches[0]
        previous = row.copy()
        stamp=datetime.now().astimezone().isoformat(timespec='milliseconds')
        if work:
            row.update(work=work,task=task,area=area)
        row.update(state=state,observed=stamp,estimate=100 if state=='Complete' else estimate)
        data['observed']=stamp
        running = _running_count(data)
        _publish(report, directory, data)
        # The roster is authoritative. Publish each event atomically after the
        # corresponding report succeeds, never for a heartbeat or a fixture.
        if report == REPORT and any(previous[k] != row[k] for k in ('state', 'work', 'task', 'area')):
            try:
                _record_event(directory, data, row, running)
            except (OSError, ValueError, RecursionError):
                print('Report saved, activity history unavailable', file=sys.stderr)
    print(agent, state, running, 'running')


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('agent')
    p.add_argument('state',choices=['Running','Complete','Blocked','Idle'])
    p.add_argument('--estimate',type=int)
    p.add_argument('--work')
    p.add_argument('--area')
    p.add_argument('--task')
    update(**vars(p.parse_args()))
