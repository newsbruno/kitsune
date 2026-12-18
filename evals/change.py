"""Change test: how long one edit takes to reach an application that already exists.

    python3 evals/change.py [--runs 30]

Both applications are the CRMs kept in evals/results/cost/crm-2026-12-07, built from one brief by one agent.
Each run changes the same headline label ("open pipeline"). No model is called and nothing is downloaded.

- Kitsune: the whole `./medium apply` command, from starting the process to the committed, checked revision.
- React: the whole `vite build` command. Serving the result and reloading the page are not counted, and neither
  is Vite's development server, which updates a developer's own page without a build.

Works on copies in a temporary folder. Needs ./build first, and React's packages in the npm cache.
"""
import argparse, json, os, shutil, statistics, subprocess, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TRIAL = ROOT / 'evals/results/cost/crm-2026-12-07'
MEDIUM = ROOT / 'target/release/medium'


def timed(command, **kw):
    start = time.perf_counter()
    done = subprocess.run(command, capture_output=True, text=True, **kw)
    ms = (time.perf_counter() - start) * 1000
    if done.returncode:
        raise SystemExit(f'{command[0]} failed: {(done.stderr or done.stdout)[-600:]}')
    return ms, done.stdout


def kitsune(home, runs):
    home.mkdir()
    shutil.copy(TRIAL / 'engine/world.db', home)
    env = {**os.environ, 'MEDIUM_HOME': str(home), 'MEDIUM_DB': str(home / 'world.db')}
    times = []
    for i in range(runs + 1):
        rev = json.loads(timed([MEDIUM, 'look', 'crm_small', 'metrics_open_label'], env=env)[1])['revision']
        batch = {'base': rev, 'author': 'timing', 'ops': [{'op': 'set', 'space': 'crm_small', 'id': 'metrics_open_label', 'fields': {'text': f'OPEN DEALS {i}'}}]}
        ms, _ = timed([MEDIUM, 'apply'], env=env, input=json.dumps(batch))
        shown = timed([MEDIUM, 'look', 'crm_small', 'metrics_open_label', '--resolved'], env=env)[1]
        assert f'OPEN DEALS {i}' in shown, shown[:400]
        times.append(ms)
    return times[1:]


def react(home, runs):
    shutil.copytree(TRIAL / 'react', home)
    timed(['npm', 'install', '--offline', '--no-audit', '--no-fund'], cwd=home)
    source = next(p for p in sorted((home / 'src').rglob('*.jsx')) if 'Open pipeline' in p.read_text())
    before, times = source.read_text(), []
    for i in range(runs + 1):
        source.write_text(before.replace('Open pipeline', f'Open deals {i}'))
        ms, _ = timed([home / 'node_modules/.bin/vite', 'build'], cwd=home)
        assert any(f'Open deals {i}' in p.read_text() for p in (home / 'dist/assets').glob('*.js'))
        times.append(ms)
    return times[1:]


if __name__ == '__main__':
    args = argparse.ArgumentParser()
    args.add_argument('--runs', type=int, default=30)
    runs = args.parse_args().runs
    with tempfile.TemporaryDirectory() as t:
        rows = [('Kitsune: one committed edit', kitsune(Path(t) / 'kitsune', runs)), ('React + Vite: one production build', react(Path(t) / 'react', runs))]
    print('| | Median | Slowest |\n|---|---:|---:|')
    for name, times in rows:
        print(f'| {name} | {statistics.median(times):.0f} ms | {max(times):.0f} ms |')
    print(f'\n{runs} runs each after one to warm up, one at a time.')
