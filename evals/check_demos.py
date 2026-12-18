"""Exercises what the demonstration agents built, through the engine, on a COPY of the demo world.

    MEDIUM_DB=/path/to/copy.db python3 evals/check_demos.py
"""
import hashlib
import json
import os
import subprocess
from pathlib import Path

BIN = str(Path(__file__).resolve().parents[1] / 'target/release/medium')
env = dict(os.environ)


def call(*a, data=None):
    p = subprocess.run([BIN, *a], input=json.dumps(data) if data else None, capture_output=True, text=True, env=env)
    if p.returncode:
        raise ValueError(p.stderr.strip())
    return json.loads(p.stdout)


def resolved(space):
    out = {}
    for it in call('look', space, '--resolved', '--full', '--limit', '0')['items']:
        r = dict(it['resolved'])
        r.update({k: it['source'][k] for k in ('action', 'drag', 'edit') if k in it['source']})
        out[it['id']] = r
    return out


def commit(*ops):
    return call('apply', data={'base': call('history', '1')['revision'], 'author': 'checker', 'ops': list(ops)})


def texts(v):
    return ' | '.join(str(r.get('text', '')) for r in v.values())


def diff(a, b):
    return sorted(k for k in a if a[k] != b.get(k))


def shot(space, t):
    req = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "see", "arguments": {"space": space, "time": t, "width": 400}}}
    p = subprocess.run([BIN, 'mcp'], input=json.dumps(req) + '\n', capture_output=True, text=True, env=env)
    return hashlib.md5(json.loads(p.stdout.splitlines()[0])['result']['content'][0]['data'].encode()).hexdigest()


res = {}
head = call('history', '1')['revision']
w = call('world')
lib = w['library']

v = resolved('company')
d = [i for i, r in v.items() if 'drag' in r][0]
commit({'op': 'activate', 'space': 'company', 'id': d, 'pointer': [20, 2]})
v2 = resolved('company')
res['D1 company: dragging ' + d] = f"{len(diff(v, v2))} entities recomputed, {sum('fault' in json.dumps(r) for r in v2.values())} faults"

res['D2 pendulum: pictures at t = 0, 0.6, 1.2 s'] = f"{len({shot('pendulum', 0), shot('pendulum', 0.6), shot('pendulum', 1.2)})} distinct"

v = resolved('planets')
clicks = [i for i, r in v.items() if isinstance(r.get('action'), list) and r['action'][0] in ('set', 'do')]
changed = []
for c in clicks[:60]:
    commit({'op': 'activate', 'space': 'planets', 'id': c})
    v2 = resolved('planets')
    n = len(diff(v, v2))
    v = v2
    if n:
        changed.append(n)
res['D3 planets: controls that changed the view'] = f"{len(changed)} of {min(60, len(clicks))}; largest change touched {max(changed) if changed else 0} entities"

res['D4 bar_chart'] = f"{lib['bar_chart'].get('type')} v{lib['bar_chart']['version']}, params {lib['bar_chart'].get('params')}; instances in rainfall: {sorted({n['of'] for n in w['spaces']['rainfall'].values() if 'of' in n})}"

v = resolved('fifths')
hit = None
for c in [i for i, r in v.items() if isinstance(r.get('action'), list) and r['action'][0] in ('set', 'do')]:
    commit({'op': 'activate', 'space': 'fifths', 'id': c})
    t = texts(resolved('fifths'))
    if 'G major' in t:
        hit = (c, t)
        break
res['D6 fifths: selecting G'] = f"via {hit[0]}; F♯ in scale: {'F♯' in hit[1] or 'F#' in hit[1]}; relative minor E shown: {'E minor' in hit[1]}" if hit else 'no control selected G major'

now = call('history', '1')['revision']
a = call('look', 'origin')['entities']
commit({'op': 'restore', 'revision': 38})
b = call('look', 'origin')['entities']
portals_then = sum(r.get('kind') == 'portal' for r in resolved('origin').values())
commit({'op': 'restore', 'revision': now})
c = call('look', 'origin')['entities']
res['D5 observatory: restore the pre-redesign revision, then return'] = f"entities {a} -> {b} ({portals_then} portals) -> {c}; spaces intact: {len(call('world')['spaces'])}"

res['capabilities in the world'] = ', '.join(f"{k} ({x.get('type', 'space')})" for k, x in lib.items())
res['history'] = f"{head} revisions by the demonstration agents"
for k, x in res.items():
    print(f'{k}\n    {x}')
