"""Draws the README's two pictures with Kitsune itself, in a throwaway world. Needs ./build first.

    python3 demo/pictures/draw.py OUTPUT_FOLDER

`numbers` is the build-time chart. Its figures come from the runs recorded in evals/results/cost:
Kitsune from after3-2026-12-16-*, HTML and React from crm-2026-12-07, agency-2026-12-07 and agency-react-2026-12-07. `ribbon` is one repeated curve."""
import json, os, shutil, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MEDIUM = ROOT / 'target/release/medium'
out = Path(sys.argv[1]).resolve()

def L(*a): return ['list', *a]
def T(id_, text, x, y, size, color, **k): return {'op': 'create', 'id': id_, 'node': {'kind': 'text', 'text': text, 'x': x, 'y': y, 'size': size, 'color': color, **k}}
def R(id_, x, y, w, h, fill, **k): return {'op': 'create', 'id': id_, 'node': {'kind': 'rect', 'x': x, 'y': y, 'w': w, 'h': h, 'fill': fill, **k}}

# request, its size, then seconds and dollars for Kitsune, one HTML file, React + Vite
RUNS = [('CRM', '15 requirements', (203, 452, 987), (0.93, 2.19, 4.56)), ('Agency system', '30 requirements', (328, 722, 687), (1.28, 3.06, 3.27))]
WHO = ('Kitsune', 'One HTML file', 'React + Vite')
numbers = [T('title', 'Same request. Same agent. Less time, less money.', 56, 40, 30, ['ink'], font='serif'),
           T('sub', 'From one written request to a finished app. Shorter is better.', 56, 84, 14, ['ink2']),
           T('head0', 'TIME', 180, 128, 11, ['ink3'], weight=650, spacing=1), T('head1', 'COST', 560, 128, 11, ['ink3'], weight=650, spacing=1)]
for g, (name, note, seconds, dollars) in enumerate(RUNS):
    top = 154 + g * 160
    numbers += [T(f'g{g}', name, 56, top, 15, ['ink'], weight=620), T(f'g{g}n', note, 180, top + 2, 12, ['ink3'])]
    for i, who in enumerate(WHO):
        y, own = top + 34 + i * 34, i == 0
        say = dict(weight=620 if own else 430)
        numbers += [T(f'g{g}w{i}', who, 168, y + 4, 13, ['ink'] if own else ['ink2'], align='right', **say)]
        for c, (value, most, shown) in enumerate(((seconds[i], 987, f'{seconds[i] // 60} min {seconds[i] % 60:02d} s'), (dollars[i], 4.56, f'${dollars[i]:.2f}'))):
            x, w = 180 + c * 380, value / most * 250
            numbers += [R(f'g{g}b{i}{c}', x, y, w, 24, ['accent'] if own else ['track'], radius=4),
                        T(f'g{g}v{i}{c}', shown, x + w + 10, y + 5, 13, ['ink'] if own else ['ink2'], **say)]
numbers += [T('foot', 'Codex, December 2026, one run each, API list prices. Drawn by Kitsune.', 56, 500, 12, ['ink3'])]

def sin(e): return ['sin', e]
i, k = ['var', 'i'], ['index']
t = ['/', ['*', 2, ['pi'], i], 360]
shift = ['*', k, 0.032]
ribbon = [
    {'op': 'create', 'id': 'ribbon', 'node': {'kind': 'group', 'x': 450, 'y': 262, 'each': ['range', 0, 64]}},
    {'op': 'create', 'id': 'line', 'node': {'kind': 'path', 'in': 'ribbon', 'x': 0, 'y': 0, 'width': 1.1, 'smooth': True,
        'color': ['tint', ['if', ['lt', k, 40], ['accent'], ['ink']], ['+', 0.16, ['*', 0.011, k]]],
        'points': ['map', ['range', 0, 361], 'i', L(
            ['*', ['-', 400, ['*', k, 2.2]], sin(['+', ['*', 2, t], shift])],
            ['*', ['-', 205, ['*', k, 1.5]], sin(['+', ['*', 3, t], ['*', 2.1, shift]])])]}}]

with tempfile.TemporaryDirectory() as home:
    env = {**os.environ, 'MEDIUM_HOME': home, 'MEDIUM_DB': f'{home}/world.db', 'MEDIUM_SEED': str(ROOT / 'worlds/initial.json')}
    def medium(*a, **kw):
        done = subprocess.run([MEDIUM, *a], env=env, capture_output=True, text=True, **kw)
        if done.returncode: sys.exit(done.stderr or done.stdout)
        return json.loads(done.stdout)
    for name, ops in (('numbers', numbers), ('ribbon', ribbon)):
        batch = {'base': medium('discover')['revision'], 'author': 'pictures', 'ops': [{'op': 'space', 'space': name}] + [{**o, 'space': name} for o in ops]}
        print(str(medium('apply', input=json.dumps(batch)))[:300])
        shutil.copy(medium('see', name, '--width', '1800', '--light')['png'], out / f'kitsune-{name}.png')
