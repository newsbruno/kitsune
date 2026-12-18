"""Quality benchmark: six reference interfaces, each built by Codex on a fresh world.

    python3 evals/quality.py LABEL [--bin PATH] [--seed PATH] [--agents-md PATH] [--only kanban,table]

The same six requests are run after each engine milestone. What is compared is the pictures
(evals/results/quality/LABEL/*.png) and the saved worlds, side by side with earlier labels.
Each request runs in its own fresh world so one result cannot lean on another. Codex only.
"""
import argparse
import json
import os
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

BRIEFS = {
    'dashboard': "Build a product analytics dashboard in a new space called dashboard for a SaaS app: four headline metrics with their change versus last month, a 12-month revenue chart with axis labels, a breakdown of signups by channel, and a table of the five most recent customers with plan and monthly value. Use realistic numbers. It should look like a polished commercial product.",
    'table': "Build a data table in a new space called table listing 12 employees (name, role, team, location, start date, salary). I want to sort by any column, filter by team with a control, see how many rows match, and select a row to highlight it. It should look like a polished commercial product.",
    'kanban': "Build a kanban board in a new space called kanban with four columns (Backlog, In progress, Review, Done) and about ten cards spread across them. Each card has a title, an owner and a priority tag. Clicking a card moves it to the next column, and each column header shows its count. It should look like a polished commercial product.",
    'calendar': "Build a month calendar in a new space called calendar for November 2026: a proper month grid with weekday headers, today highlighted, about eight events shown on their days with coloured categories, and a side panel listing the events of the selected day. Clicking a day selects it. It should look like a polished commercial product.",
    'settings': "Build an account settings screen in a new space called settings: a left navigation with five sections, and for the selected section a form with labelled text fields I can type into, toggles I can switch, a plan selector with three options, and a save bar that appears only when something changed. It should look like a polished commercial product.",
    'flow': "Build a data pipeline diagram in a new space called flow: eight processing stages as nodes connected by labelled arrows from sources on the left to outputs on the right, each node showing its name, status and throughput, with a detail panel for the selected node. Clicking a node selects it. It should look like a polished commercial product.",
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('label')
    ap.add_argument('--bin', default=str(ROOT / 'target/release/medium'))
    ap.add_argument('--seed', default=str(ROOT / 'worlds/initial.json'))
    ap.add_argument('--agents-md', default=str(ROOT / 'AGENTS.md'))
    ap.add_argument('--only', default='')
    ap.add_argument('--timeout', type=int, default=900)
    a = ap.parse_args()
    out = ROOT / 'evals/results/quality' / a.label
    out.mkdir(parents=True, exist_ok=True)
    for name, brief in BRIEFS.items():
        if (a.only and name not in a.only.split(',')) or (out / f'{name}.json').exists():
            continue
        work = Path(tempfile.mkdtemp(prefix=f'medium-quality-{name}-'))
        (work / '.medium').mkdir()
        shutil.copy(a.agents_md, work / 'AGENTS.md')
        shim = work / 'medium'
        shim.write_text(f'#!/bin/sh\nhere="$(cd "$(dirname "$0")" && pwd)"\nMEDIUM_HOME="$here" MEDIUM_DB="$here/.medium/world.db" MEDIUM_SEED="{a.seed}" exec "{a.bin}" "$@"\n')
        shim.chmod(0o755)
        env = {k: v for k, v in os.environ.items() if not k.startswith('MEDIUM_') and k != 'CLAUDECODE'}
        start = time.time()
        try:
            p = subprocess.run(['codex', 'exec', '--json', '--skip-git-repo-check', '--ephemeral', '-s', 'workspace-write', '-C', str(work), brief], cwd=work, env=env, capture_output=True, text=True, timeout=a.timeout)
            log, timed_out = p.stdout, False
        except subprocess.TimeoutExpired as e:
            log, timed_out = (e.stdout.decode(errors='replace') if isinstance(e.stdout, bytes) else (e.stdout or '')), True
        seconds = round(time.time() - start, 1)

        def engine(*args):
            r = subprocess.run([str(shim), *args], capture_output=True, text=True)
            return r.stdout if r.returncode == 0 else ''
        world = engine('world')
        (out / f'{name}.world.json').write_text(world)
        (out / f'{name}.agent.jsonl').write_text(log[-400000:])
        spaces = json.loads(world)['spaces'] if world else {}
        built = name in spaces
        if built:
            engine('see', name, '--width', '1600', '--out', str(out / f'{name}.png'))
        tokens = {}
        for line in log.splitlines():
            try:
                u = json.loads(line).get('usage')
            except ValueError:
                continue
            if isinstance(u, dict):
                tokens = {'input': tokens.get('input', 0) + u.get('input_tokens', 0), 'output': tokens.get('output', 0) + u.get('output_tokens', 0)}
        nodes = spaces.get(name, {})
        row = {'brief': name, 'built': built, 'timed_out': timed_out, 'seconds': seconds, 'entities': len(nodes), 'bytes': len(json.dumps(nodes)),
               'kinds': {k: sum(n.get('kind') == k for n in nodes.values()) for k in sorted({n.get('kind') for n in nodes.values()})},
               'clickable': sum('action' in n for n in nodes.values()), 'revisions': json.loads(engine('history', '1') or '{"revision":0}')['revision'], 'tokens': tokens}
        (out / f'{name}.json').write_text(json.dumps(row, indent=1))
        print(json.dumps(row), flush=True)
        shutil.rmtree(work, ignore_errors=True)


if __name__ == '__main__':
    main()
