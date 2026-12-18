"""Draws the pictures on the home screen's example cards, in both themes, in a throwaway world. Needs ./build first.

    python3 demo/pictures/examples.py"""
import json, os, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MEDIUM = ROOT / 'target/release/medium'
for file in sorted((ROOT / 'crates/viewer/src/examples').glob('*.json')):
    doc = json.loads(file.read_text())
    with tempfile.TemporaryDirectory() as home:
        env = {**os.environ, 'MEDIUM_HOME': home, 'MEDIUM_DB': f'{home}/world.db', 'MEDIUM_SEED': str(ROOT / 'worlds/initial.json'), 'MEDIUM_TODAY': doc['made']}
        app = Path(home) / 'app.json'
        app.write_text(json.dumps({**doc, 'space': 'app', 'title': file.stem}))
        def medium(*a):
            done = subprocess.run([MEDIUM, *a], env=env, capture_output=True, text=True)
            if done.returncode: sys.exit(done.stderr or done.stdout)
            return json.loads(done.stdout)
        space = medium('open', str(app))['space']
        for theme in ('light', 'dark'):
            medium('see', space, '--window', '1000x620', '--width', '560', '--out', str(file.with_name(f'{file.stem}-{theme}.png')), f'--{theme}')
    print(file.stem)
