"""Assemble dashboard data for the local server or an offline file snapshot."""
import json
import re
import stat
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / 'out' / 'dashboard'
MAX_ROSTER_BYTES = 256 * 1024
MAX_ACTIVITY_BYTES = 512 * 1024
MAX_ACTIVITY_EVENTS = 120
WORK_AREAS = ('game', 'renderer', 'gui', 'launcher', 'core', 'plugins',
              'security', 'bench', 'research', 'delivery')


def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def section(key):
    family, n = key.split('-')
    if family == 'ARC':
        return ['core', 'core', 'renderer', 'gui', 'plugins', 'launcher', 'core', 'gui'][int(n)-1]
    if family == 'UI':
        return 'gui' if int(n) in (1, 2, 4, 7) else 'launcher'
    return dict(GOV='delivery', RES='research', HOST='game', KSS='gui', GUI='gui',
                SDK='plugins', CAT='plugins', EXT='plugins', SEC='security', GPU='renderer',
                SH='renderer', PERF='bench', SHIP='delivery', QA='delivery',
                GATE='delivery', LATER='delivery')[family]


def native_capture():
    import hashlib
    report = OUT / 'native.json'
    if not report.is_file():
        return None
    record = read(report)
    if not re.fullmatch(r'native-[a-z0-9_]{8}', record['directory']):
        return None
    for key, name in [('image', 'view.png'), ('trace', 'ticks.csv')]:
        artifact = OUT / record['directory'] / name
        if (not artifact.is_file() or artifact.resolve() != artifact or
                artifact.stat().st_size > 2**20 or
                hashlib.sha256(artifact.read_bytes()).hexdigest() != record[key]):
            return None
    return record


def ledger():
    rows=[]
    for line in (ROOT/'docs/matrix.md').read_text(encoding='utf-8').splitlines():
        if not re.match(r'^\| [A-Z]+-\d+',line):
            continue
        key,title,stage,needs,accept,status,evidence=[x.strip() for x in line.split('|')[1:-1]]
        if status not in ('Verified','Partial','Open','Blocked','Deferred'):
            raise ValueError(key)
        rows.append(dict(id=key,title=title,stage=stage,needs=needs,accept=accept,status=status,
                         evidence=evidence,area=section(key)))
    if not rows or len({r['id'] for r in rows})!=len(rows):
        raise ValueError("Empty ledger or duplicate ID")
    return rows


def progress_alerts(rows):
    """Only the Java 1.8.9 Gameplay bar triggers owner notifications."""
    active = [row for row in rows if row.get('area') == 'game' and row['status'] != 'Deferred']
    total = len(active)
    verified = sum(row['status'] == 'Verified' for row in active)
    tenths = (2000 * verified + total) // (2 * total) if total else 0
    # Use the exact fraction for milestones, reserving rounding for display.
    marks = [*range(3, 100, 3), 100] if total else []
    return dict(verified=verified, total=total, percent=tenths / 10,
                next=next((n for n in marks if n * total > 100 * verified), None),
                crossed=[n for n in marks if n * total <= 100 * verified])


def _timestamp(value):
    # Require the timezone and calendar format parsed consistently by the browser.
    if not isinstance(value, str) or not re.fullmatch(
            r'[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}'
            r'(?:\.[0-9]{1,6})?(?:Z|[+-][0-9]{2}:[0-5][0-9])', value):
        raise ValueError('Invalid observation timestamp')
    datetime.fromisoformat(value.replace('Z', '+00:00'))


def _validate_assignment(agent, tasks):
    worker = agent['id']
    if not isinstance(worker, str) or not re.fullmatch(r'[A-Za-z0-9_-]{1,64}', worker):
        raise ValueError('Invalid agent ID')
    work = agent['work']
    if not isinstance(work, str) or len(work) > 512 or not work.strip() or not work.isprintable():
        raise ValueError('Invalid assignment description')
    if not isinstance(agent['task'], str) or agent['task'] not in tasks:
        raise ValueError('Unknown linked task')
    if agent['state'] not in ('Running', 'Complete', 'Blocked', 'Idle'):
        raise ValueError('Invalid assignment state')
    if 'observed' in agent:
        _timestamp(agent['observed'])


def validate_roster(state, rows):
    if (not isinstance(state, dict) or set(state) != {'observed', 'agents'}
            or not isinstance(state['agents'], list)):
        raise ValueError('Invalid team report')
    _timestamp(state['observed'])
    tasks = {row['id'] for row in rows}
    required = {'id', 'area', 'task', 'work', 'state', 'estimate'}
    seen = set()
    for agent in state['agents']:
        if not isinstance(agent, dict) or set(agent) not in (required, required | {'observed'}):
            raise ValueError('Invalid assignment fields')
        _validate_assignment(agent, tasks)
        if agent['id'] in seen:
            raise ValueError('Duplicate agent ID')
        seen.add(agent['id'])
        # An assignment may span areas, and multiple workers can share a task.
        if agent['area'] not in WORK_AREAS:
            raise ValueError('Invalid assignment area')
        estimate = agent['estimate']
        if estimate is not None and (type(estimate) is not int or not 0 <= estimate <= 100):
            raise ValueError('Invalid assignment estimate')


def read_roster(path, *, max_bytes=MAX_ROSTER_BYTES):
    def distinct_fields(pairs):
        result = dict(pairs)
        if len(result) != len(pairs):
            raise ValueError('Duplicate roster field')
        return result

    with path.open('rb') as stream:
        raw = stream.read(max_bytes + 1)
    if len(raw) > max_bytes:
        raise ValueError('Team report too large')
    try:
        return json.loads(raw.decode('utf-8-sig'), object_pairs_hook=distinct_fields)
    except RecursionError as error:
        raise ValueError('Excessive team report nesting') from error


def read_activity(path, state, rows, *, strict=False):
    """Return newest first. Writers use strict mode to distinguish missing from corrupt."""
    try:
        if not stat.S_ISREG(path.lstat().st_mode) or path.resolve(strict=True) != path:
            raise ValueError('Unexpected assignment history path')
        history = read_roster(path, max_bytes=MAX_ACTIVITY_BYTES)
        if not isinstance(history, dict) or set(history) != {'events'}:
            raise ValueError('Invalid assignment history')
        events = history['events']
        if not isinstance(events, list) or len(events) > MAX_ACTIVITY_EVENTS:
            raise ValueError('Invalid event list')
        tasks = {row['id'] for row in rows}
        workers = {agent['id'] for agent in state['agents']}
        fields = {'observed', 'id', 'work', 'task', 'state', 'running'}
        for event in events:
            if not isinstance(event, dict) or set(event) != fields:
                raise ValueError('Invalid event fields')
            _validate_assignment(event, tasks)
            if event['id'] not in workers:
                raise ValueError('Unknown worker in assignment history')
            count = event['running']
            if type(count) is not int or not 0 <= count <= min(20, len(workers)):
                raise ValueError('Invalid running count')
        # Preserve writer order even when two transitions share a millisecond.
        return events[::-1]
    except (OSError, ValueError):
        if strict:
            raise
        return []


def _assignment_lock(timeout):
    # Import lazily because team uses the validators here. Never acquire this
    # non-reentrant lock from read_activity, which the writer calls directly.
    if __package__:
        from . import team
    else:
        import team
    return team._writer(HERE / 'agents.json', timeout=timeout)


def _read_pair(rows):
    state = read_roster(HERE / 'agents.json')
    validate_roster(state, rows)
    return state, read_activity(OUT / 'activity.json', state, rows)


def _assignment_snapshot(rows):
    """Read both files in one writer-free interval, before slower render checks."""
    lock = OUT / 'agents.lock'
    # A first writer creates the lock file before changing the roster and never
    # removes it. Avoid creating lock files for an untouched, read-only snapshot.
    if not lock.exists():
        pair = _read_pair(rows)
        if not lock.exists():
            return pair

    with _assignment_lock(timeout=1):
        return _read_pair(rows)


def snapshot():
    rows = ledger()
    return _assemble(rows, *_assignment_snapshot(rows))


def _assemble(rows, state, activity):
    reviews=[read(f) for role in ('basic','medium','expert')
             if (f:=HERE/'reviews'/f'{role}.json').is_file()]
    report=HERE/'renders/report.json'
    renders=read(report) if report.is_file() else {}
    for frame in renders.get('frames',[]):
        import hashlib
        if frame['file'] not in ('dawn.png','dusk.png','night.png'):
            raise ValueError("Unexpected render name")
        if hashlib.sha256((report.parent/frame['file']).read_bytes()).hexdigest()!=frame['png_sha256']:
            raise ValueError("Changed render")
    logo=(ROOT/'prototypes/identity.html').read_text(encoding='utf8')
    symbol=re.search(r'<symbol id="profile".*?</symbol>',logo,re.S)[0]
    index=(ROOT/'TODO.md').read_text(encoding='utf-8-sig')
    milestone=re.search(r'^\*\*((?:Stage )?\d+\b[^*\n]*)\*\*',index,re.M)
    data=dict(rows=rows,team=state,reviews=reviews,renders=renders,brand=symbol,native=native_capture(),
              activity=activity, progressAlerts=progress_alerts(rows),
              milestone=milestone[1] if milestone else None,
              workspace={name:(ROOT/name).is_file() for name in ('Cargo.toml','Cargo.lock')},
              generated=datetime.now().astimezone().isoformat(timespec='microseconds'))
    return data


def save_offline(previous=None, *, timeout=1):
    """Publish on startup, explicit refresh, assignment changes or a missing file."""
    import tempfile
    if OUT.resolve() != OUT:
        raise ValueError('Redirected dashboard output')
    OUT.mkdir(exist_ok=True, parents=True)
    target = OUT / 'state.js'
    rows = ledger()
    # Serialize manual and automatic publication with assignment updates.
    # A busy mirror skips its tick instead of delaying an incoming request.
    with _assignment_lock(timeout):
        state, activity = _read_pair(rows)
        if (previous is not None and previous['rows'] == rows and previous['team'] == state
                and previous['activity'] == activity and target.is_file()):
            return previous
        data = _assemble(rows, state, activity)
        payload = json.dumps(data, ensure_ascii=True, allow_nan=False).replace('<', r'\u003c')
        tmp = tempfile.NamedTemporaryFile(dir=OUT, delete=False)
        staged = Path(tmp.name)
        try:
            with tmp:
                tmp.write(f'window.kestrelUpdate({payload});\n'.encode('ascii'))
            staged.replace(target)
        finally:
            staged.unlink(missing_ok=True)
        return data


def main(quiet=False):
    data = save_offline()
    if not quiet:
        print(len(data['rows']),'requirements,',len(data['team']['agents']),'agents,',len(data['reviews']),'reviews,',len(data['renders'].get('frames',[])),'renders')
        if __package__:
            from . import progress
        else:
            import progress
        progress.report(data['progressAlerts'])


if __name__=='__main__':
    main()
