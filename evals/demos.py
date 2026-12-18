"""The six demonstrations, run by real agents in sequence on ONE persistent world.

    python3 evals/demos.py            # runs every step not yet recorded
    python3 evals/demos.py d6         # runs one step

Each step is a fresh headless agent session in a folder holding only AGENTS.md and the
`medium` shim. Later steps see what earlier ones built, as a person's world would.
Checks are structural and run through the engine; pictures are saved for a human to judge.
"""
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('run', ROOT / 'evals/run.py')
run = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run)
OUT = ROOT / 'evals/results/demos'
WORK = OUT / 'work'
BIN = ROOT / 'target/release/medium'

STEPS = [
    ('d1', 'claude', "Create an interactive environment where I can understand the relationship between my company's revenue, expenses and hiring plans. Make it a new space called company and give me a way into it from the Observatory."),
    ('d1b', 'codex', "In the company space: make it easier to understand, add a forecasting tool for the next 24 months, and remember this capability for future use."),
    ('d2', 'codex', "Build an interactive pendulum I can play with in a new space called pendulum: let me change its length and gravity and watch it swing in real time. Add a way in from the Observatory."),
    ('d3', 'claude', "Build me a small data explorer in a new space called planets for the eight planets (name, radius in km, number of moons, distance from the sun in AU). I want to sort by any column and click a planet to see its details. Add a way in from the Observatory."),
    ('d4a', 'claude', "The world has no bar chart. Create one as a reusable capability that takes a list of values, and register it so it can be used anywhere later. Show it working in the workshop."),
    ('d4b', 'codex', "In a new space called rainfall, show the average monthly rainfall of Lisbon. Reuse what this world already offers rather than building from scratch. Add a way in from the Observatory."),
    ('d5', 'claude', "The Observatory is getting crowded. Redesign its navigation yourself: arrange every way into a space as a tidy grid of live portals with names, keep the knot, and make sure every existing space is still reachable."),
    ('d6', 'codex', "I'm learning music theory. In a new space called fifths, build something that lets me explore the circle of fifths: I pick a key and see its major scale notes and its main chords. Add a way in from the Observatory."),
]


# A second, Codex-only set, run on the restyled starter world to see whether agents pick up its look.
STYLE_STEPS = [
    ('s1', 'codex', "Create an interactive environment where I can understand the relationship between my company's revenue, expenses and hiring plans. Make it a new space called company and give me a way into it from the Observatory."),
    ('s2', 'codex', "I want to understand my sleep. In a new space called sleep, let me enter how many hours I slept on each of the last seven nights and show me the week at a glance: a chart, my average, and whether I am meeting an 8-hour goal I can adjust. Add a way in from the Observatory."),
]
if len(sys.argv) > 1 and sys.argv[1] == 'style':
    sys.argv.pop(1)
    STEPS = STYLE_STEPS
    OUT = ROOT / 'evals/results/style'
    WORK = OUT / 'work'


def engine():
    e = run.RustEngine(WORK)
    e.env['MEDIUM_SEED'] = str(ROOT / 'worlds/initial.json')
    return e


def facts(e, before):
    """What changed, measured through the engine."""
    w = e.world()
    out = {'spaces_added': [s for s in w['spaces'] if s not in before['spaces']], 'capabilities_added': [c for c in w['library'] if c not in before['library']],
           'origin_doors': sorted({n.get('space') or n['action'][1] for n in w['spaces']['origin'].values() if n.get('kind') == 'portal' or (isinstance(n.get('action'), list) and n['action'][0] == 'go')})}
    for s in out['spaces_added'] + [s for s in before['spaces'] if w['spaces'][s] != before['spaces'][s]]:
        nodes = w['spaces'][s]
        text = json.dumps(nodes)
        out[s] = {'entities': len(nodes), 'bytes': len(text), 'paths': sum(n.get('kind') == 'path' for n in nodes.values()),
                  'clickable': sum('action' in n for n in nodes.values()), 'draggable': sum('drag' in n for n in nodes.values()), 'typeable': sum('edit' in n for n in nodes.values()),
                  'computed_fields': sum(isinstance(v, list) for n in nodes.values() for k, v in n.items() if k not in ('action', 'drag')),
                  'uses_clock': '["time"]' in text, 'theme_colour_uses': sum(text.count(f'["{c}"]') for c in ('ink', 'ink2', 'ink3', 'surface', 'line', 'track', 'accent', 'blue', 'coral', 'good', 'warn', 'raised')),
                  'literal_colours': len({m for m in __import__('re').findall(r'"#[0-9a-fA-F]{6,8}"', text)}), 'part_instances': sorted({n['of'] for n in nodes.values() if 'of' in n}),
                  'faults': len(e.call('look', s).get('faults', []))}
    return out


def step(key, agent, prompt):
    WORK.mkdir(parents=True, exist_ok=True)
    (WORK / '.medium').mkdir(exist_ok=True)
    for f in ('AGENTS.md',):
        shutil.copy(ROOT / f, WORK / f)
    (WORK / 'CLAUDE.md').write_text('@AGENTS.md\n')
    log = WORK / '.medium/calls.jsonl'
    log.unlink(missing_ok=True)
    shim = WORK / 'medium'
    shim.write_text(run.RS_SHIM.format(real=BIN, seed=ROOT / 'worlds/initial.json'))
    shim.chmod(0o755)
    e = engine()
    before = e.world()
    rev0 = e.call('history', '1')['revision']
    env = dict(os.environ)
    for k in ('CLAUDECODE', 'MEDIUM_DB', 'MEDIUM_SEED', 'MEDIUM_CALL_LOG'):
        env.pop(k, None)
    start = time.time()
    try:
        p = subprocess.run(run.agent_command(agent, prompt, WORK, 'cli', {}), cwd=WORK, env=env, capture_output=True, text=True, timeout=720)
        stdout, timed_out = p.stdout, False
    except subprocess.TimeoutExpired as ex:
        stdout, timed_out = (ex.stdout.decode(errors='replace') if isinstance(ex.stdout, bytes) else (ex.stdout or '')), True
    calls = []
    for line in (log.read_text().splitlines() if log.exists() else []):
        try:
            calls.append(json.loads(line))
        except ValueError:
            pass
    f = facts(e, before)
    for s in [k for k in f if isinstance(f[k], dict)] + ['origin']:
        try:
            e.call('see', s, '--width', '1200', '--out', str(OUT / f'{key}-{s}.png'))
        except ValueError:
            pass
    applies = [c for c in calls if c['verb'] == 'apply']
    row = {'step': key, 'agent': agent, 'prompt': prompt, 'seconds': round(time.time() - start, 1), 'timed_out': timed_out, 'revisions': [rev0, e.call('history', '1')['revision']],
           'engine_calls': len(calls), 'verbs': {v: sum(c['verb'] == v for c in calls) for v in sorted({c['verb'] for c in calls})}, 'applies': len(applies),
           'rejected_applies': sum(not c['ok'] for c in applies), 'errors': sorted({c['error'] for c in calls if c.get('error')}),
           'bytes_sent': sum(c['bytes_in'] for c in calls), 'bytes_read': sum(c['bytes_out'] for c in calls), 'tokens': run.usage_from(agent, stdout), 'facts': f}
    (OUT / f'{key}.agent.txt').write_text(stdout[-200000:])
    with open(OUT / 'summary.jsonl', 'a') as fh:
        fh.write(json.dumps(row) + '\n')
    print(json.dumps(row), flush=True)


if __name__ == '__main__':
    OUT.mkdir(parents=True, exist_ok=True)
    done = {json.loads(l)['step'] for l in (OUT / 'summary.jsonl').read_text().splitlines()} if (OUT / 'summary.jsonl').exists() else set()
    for key, agent, prompt in STEPS:
        if (len(sys.argv) > 1 and key not in sys.argv[1:]) or (len(sys.argv) == 1 and key in done):
            continue
        step(key, agent, prompt)
