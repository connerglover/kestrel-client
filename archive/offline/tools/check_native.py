"""Reproduce the local 1.8.9 replay. All captures stay under ignored out/."""
import argparse
import csv
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
GAME = ROOT / 'crates/game'
PINS = {
    'client/MinecraftClient': '1a48e6f48c8d9f06092d6a7ba266065c68138bd6f11de822608d092005180f97',
    'entity/Entity': 'cd048ca7c6d66a7555e81c8506d32387b4b671afa8a92bc3454da122931c7990',
    'entity/LivingEntity': 'fccee7776611214389ac760b4b97c98200e4bce261439df2a0f1f7b0a4ad9508',
    'client/input/KeyboardInput': '57c373964a7a53ea36757ba3deaded89344336df1dffaa29e2a9e1a86573bdf0',
    'entity/player/ClientPlayerEntity': 'a5da76d2e5a83d70465b39b34027ab287e896b1cb5a824da2a36dfc3321de301',
    'world/World': '55c738d004bd7826bec11849a0cb234bebd2c4ccd2c06fc6903b06a6732f38d7',
}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    root = parser.parse_args().source.resolve(strict=True)
    for key, expected in PINS.items():
        src = root / 'net/minecraft' / (key + '.java')
        require(src.stat().st_size < 2**20 and sha256(src.read_bytes()).hexdigest() == expected,
                'Source differs from recorded reference for ' + key)

    exe = ROOT / 'target/debug' / ('kestrel-replay.exe' if os.name == 'nt' else 'kestrel-replay')
    steps = (GAME / 'examples/steps.txt').read_bytes()
    out = ROOT / 'out/dashboard'
    out.mkdir(exist_ok=True, parents=True)
    work = Path(tempfile.mkdtemp(dir=out, prefix='native-'))

    def run(name, commands=steps):
        return subprocess.run([exe, root, name], cwd=work, input=commands,
                              capture_output=True, timeout=60)

    first = run('view.png')
    require(first.returncode == 0, first.stderr)
    pixels = (work / 'view.png').read_bytes()
    require(pixels[:8] == b'\x89PNG\r\n\x1a\n' and
            pixels[16:24] == b'\x00\x00\x02\x80\x00\x00\x01\x68', 'Expected 640 by 360')
    rows = list(csv.DictReader(io.StringIO(first.stdout.decode('ascii'))))
    require(len(rows) == 49 and rows[-1]['grounded'] == 'true', 'Landing')
    require([r['edit'] for r in rows if r['edit']] == [
        'oak@0:4:3', 'stone@0:4:2', 'stone@0:4:1', 'dirt@0:5:1', 'break@0:5:1', 'oak@0:5:1'
    ], 'Changes to local blocks')
    walls = sum(r['wall'] == 'true' for r in rows)
    air = sum(r['grounded'] == 'false' for r in rows)
    require(walls == 14 and air == 11, 'Contact and jump timings')
    second = run('repeat.png')
    require(second.returncode == 0 and first.stdout == second.stdout and
            pixels == (work / 'repeat.png').read_bytes(), 'Replay mismatch')
    require(run('view.png', b'1 - 0 0 -').returncode != 0 and
            (work / 'view.png').read_bytes() == pixels, 'Overwrote existing capture')
    require(run('invalid.png', b'12001 - 0 0 -').returncode != 0 and
            not (work / 'invalid.png').exists(), 'Input limit')
    (work / 'ticks.csv').write_bytes(first.stdout)
    report = dict(directory=work.name, ticks=len(rows), wall=walls, air=air,
                  image=sha256(pixels).hexdigest(), trace=sha256(first.stdout).hexdigest(),
                  executable=sha256(exe.read_bytes()).hexdigest(), steps=sha256(steps).hexdigest())
    with tempfile.NamedTemporaryFile(dir=out, delete=False, mode='w', encoding='ascii') as handle:
        json.dump(report, handle, indent=2)
    Path(handle.name).replace(out / 'native.json')
    print(json.dumps(report, indent=2))
    subprocess.run([os.sys.executable, '-B', ROOT / 'tools/dashboard/refresh.py'], check=True)


if __name__ == '__main__':
    main()
