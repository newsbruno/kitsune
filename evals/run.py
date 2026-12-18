"""Real-agent trials against a disposable world. Sequential, one agent process at a time.

    python3 evals/run.py LABEL [--engine python|rust] [--front cli|mcp] [--agents claude,codex] [--tasks finance,curve,board]

Each trial gets an empty working folder holding only the agent instructions and (for the
CLI front) a `medium` shim. Every engine call is logged by the shim or by the binary, so
operation counts and invalid-operation rates are measured, not self-reported. Results are
checked by exercising the built objects through the engine. These runs spend agent quota.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LEGACY = ROOT / 'legacy/python'
BINARY = ROOT / 'target/release/medium'
FIXTURE = ROOT / 'spec/fixtures/prototype-world.json'
sys.dont_write_bytecode = True
sys.path.insert(0, str(LEGACY))
import kernel  # noqa: E402

PY_SHIM = '''#!/bin/sh
here="$(cd "$(dirname "$0")" && pwd)"
export MEDIUM_DB="$here/.medium/world.sqlite" PYTHONDONTWRITEBYTECODE=1
in="$here/.medium/in.$$"; out="$here/.medium/out.$$"; : > "$in"
[ "$1" = apply ] && cat > "$in"
python3 "{real}" "$@" < "$in" > "$out" 2> "$out.err"; rc=$?
cat "$out"; cat "$out.err" >&2
ok=true; [ $rc -ne 0 ] && ok=false
printf '{{"via":"cli","verb":"%s","ok":%s,"bytes_in":%d,"bytes_out":%d}}\\n' "$1" "$ok" "$(wc -c < "$in")" "$(cat "$out" "$out.err" | wc -c)" >> "$here/.medium/calls.jsonl"
rm -f "$in" "$out" "$out.err"; exit $rc
'''
RS_SHIM = '''#!/bin/sh
here="$(cd "$(dirname "$0")" && pwd)"
MEDIUM_DB="$here/.medium/world.db" MEDIUM_SEED="{seed}" MEDIUM_CALL_LOG="$here/.medium/calls.jsonl" exec "{real}" "$@"
'''

TASKS = {
    'finance': "In the Capital space (its id is plan) add an editable Cash reserve assumption that starts at 120000, with minus and plus controls that step by 10000. Add a runway readout: when the monthly surplus is negative it shows how many months the reserve lasts, otherwise it says Profitable. Verify the calculation.",
    'curve': "Create a new space called lissajous that draws a Lissajous curve, x = sin(a*t + d), y = sin(b*t), with at least 60 line segments. Give me clickable controls that change a and b between 1 and 5 so the curve reshapes. Add a link to it from the Observatory.",
    'board': "Create a space called tasks with a small task board: five tasks, where clicking a task cycles its status through todo, doing and done, and live counts of how many tasks are in each status.",
}


class PythonEngine:
    def __init__(self, work):
        self.db = kernel.connect(work / '.medium/world.sqlite')

    def world(self):
        return kernel.read(self.db)[1]

    def resolved(self, space):
        return kernel.project(self.world()['spaces'][space])

    def commit(self, *ops):
        kernel.commit(self.db, {'base': kernel.head(self.db), 'author': 'checker', 'ops': list(ops)})


class RustEngine:
    def __init__(self, work):
        self.env = dict(os.environ, MEDIUM_DB=str(work / '.medium/world.db'), MEDIUM_SEED=str(FIXTURE))
        self.env.pop('MEDIUM_CALL_LOG', None)

    def call(self, *args, data=None):
        p = subprocess.run([str(BINARY), *args], input=json.dumps(data) if data else None, capture_output=True, text=True, env=self.env)
        if p.returncode:
            raise ValueError(p.stderr.strip())
        return json.loads(p.stdout)

    def world(self):
        return self.call('world')

    def resolved(self, space):
        out = {}
        for item in self.call('look', space, '--resolved', '--full', '--limit', '0')['items']:
            row = dict(item['resolved'])
            if 'action' in item['source']:
                row['action'] = item['source']['action']
            out[item['id']] = row
        return out

    def commit(self, *ops):
        self.call('apply', data={'base': self.call('history', '1')['revision'], 'author': 'checker', 'ops': list(ops)})


def numbers_in(view):
    out = []
    for row in view.values():
        for v in row.values():
            if type(v) in (int, float):
                out.append(float(v))
            elif isinstance(v, str):
                for tok in v.replace('$', ' ').replace(',', '').split():
                    try:
                        out.append(float(tok))
                    except ValueError:
                        pass
    return out


def texts_in(view):
    return ' | '.join(str(r.get('text', '')) for r in view.values())


def is_set(row):
    a = row.get('action')
    return isinstance(a, list) and a and a[0] == 'set'


def check_finance(e):
    nodes = e.world()['spaces']['plan']
    reserve = [i for i, n in nodes.items() if n.get('value') == 120000]
    assert reserve, 'no state holding 120000'
    r = reserve[0]
    setters = [i for i, n in nodes.items() if is_set(n) and n['action'][1] == r]
    assert len(setters) >= 2, 'reserve needs two controls'
    assert 'profitable' in texts_in(e.resolved('plan')).lower(), 'no Profitable readout while surplus is positive'
    for s in setters:
        e.commit({'op': 'activate', 'space': 'plan', 'id': s})
    assert e.resolved('plan')[r]['value'] == 120000, 'minus then plus should return to 120000'
    e.commit({'op': 'patch', 'space': 'plan', 'id': 'cost', 'fields': {'value': 100000}})
    view = e.resolved('plan')   # surplus is now -32000, runway = 3.75 months
    assert any(abs(x - 3.75) <= 0.26 for x in numbers_in(view)), 'runway of about 3.75 months not shown'
    assert 'profitable' not in texts_in(view).lower(), 'still says Profitable while losing money'


def check_curve(e):
    w = e.world()
    assert 'lissajous' in w['spaces'], 'space missing'
    before = e.resolved('lissajous')
    lines = [i for i, r in before.items() if r['kind'] == 'line']
    paths = [i for i, r in before.items() if r['kind'] == 'path' and len(r.get('points', [])) >= 61]
    assert len(lines) >= 60 or paths, f'only {len(lines)} segments and no path with 61 or more points'
    controls = [i for i, r in before.items() if is_set(r)]
    assert len(controls) >= 2, 'need controls for a and b'
    moved = 0
    for c in controls:
        e.commit({'op': 'activate', 'space': 'lissajous', 'id': c})
        after = e.resolved('lissajous')
        moved = max(moved, sum(before[i] != after[i] for i in lines), 60 * sum(before[i]['points'] != after[i]['points'] for i in paths))
        before = after
    assert moved >= 30, 'no control reshaped the curve'
    assert any(r.get('action') == ['go', 'lissajous'] for r in e.resolved('origin').values()), 'no link from the Observatory'
    return {'curve_entities': len(paths) if paths else len(lines), 'space_bytes': len(json.dumps(w['spaces']['lissajous']))}


def check_board(e):
    assert 'tasks' in e.world()['spaces'], 'space missing'
    view = e.resolved('tasks')
    controls = [i for i, r in view.items() if is_set(r)]
    assert len(controls) >= 5, f'only {len(controls)} clickable tasks'
    seen = [view]
    for _ in range(3):
        e.commit({'op': 'activate', 'space': 'tasks', 'id': controls[0]})
        seen.append(e.resolved('tasks'))
    assert seen[0] != seen[1] != seen[2] and seen[0] != seen[2], 'status does not pass through three distinct states'
    assert seen[3] == seen[0], 'three clicks should return to the starting state'
    assert sum(seen[0][i] != seen[1][i] for i in seen[0]) >= 2, 'a click changed the task but no count'


CHECKS = {'finance': check_finance, 'curve': check_curve, 'board': check_board}


def agent_command(agent, prompt, work, front, mcp_env):
    if agent == 'claude':
        cmd = ['claude', '-p', prompt, '--output-format', 'json', '--no-session-persistence', '--strict-mcp-config', '--setting-sources', 'project']
        if front == 'mcp':
            (work / 'mcp.json').write_text(json.dumps({'mcpServers': {'medium': {'command': str(BINARY), 'args': ['mcp'], 'env': mcp_env}}}))
            return cmd + ['--mcp-config', 'mcp.json', '--allowedTools', 'mcp__medium', 'Read']
        return cmd + ['--allowedTools', 'Bash(./medium:*)', 'Bash(echo:*)', 'Bash(cat:*)', 'Bash(printf:*)', 'Read', 'Write', 'Edit']
    cmd = ['codex', 'exec', '--json', '--skip-git-repo-check', '--ephemeral', '-s', 'workspace-write', '-C', str(work)]
    if front == 'mcp':
        env = ', '.join(f'{k} = {json.dumps(v)}' for k, v in mcp_env.items())
        cmd += ['-c', f'mcp_servers.medium.command={json.dumps(str(BINARY))}', '-c', 'mcp_servers.medium.args=["mcp"]', '-c', f'mcp_servers.medium.env={{{env}}}']
    return cmd + [prompt]


def usage_from(agent, stdout):
    tokens = {}
    try:
        if agent == 'claude':
            j = json.loads(stdout)
            u = j.get('usage', {})
            tokens = {'input': u.get('input_tokens', 0) + u.get('cache_creation_input_tokens', 0) + u.get('cache_read_input_tokens', 0),
                      'output': u.get('output_tokens', 0), 'turns': j.get('num_turns'), 'cost_usd': j.get('total_cost_usd'), 'denials': len(j.get('permission_denials') or [])}
        else:
            for line in stdout.splitlines():
                try:
                    e = json.loads(line)
                except ValueError:
                    continue
                u = e.get('usage') or (e.get('msg') or {}).get('usage')
                if isinstance(u, dict):
                    tokens = {'input': tokens.get('input', 0) + u.get('input_tokens', 0), 'output': tokens.get('output', 0) + u.get('output_tokens', 0),
                              'cached_input': tokens.get('cached_input', 0) + u.get('cached_input_tokens', 0)}
    except ValueError:
        pass
    return tokens


def trial(agent, task, a, out_dir):
    work = Path(tempfile.mkdtemp(prefix=f'medium-{agent}-{task}-'))
    (work / '.medium').mkdir()
    (work / 'AGENTS.md').write_text(Path(a.instructions).read_text())
    (work / 'CLAUDE.md').write_text('@AGENTS.md\n')
    mcp_env = {'MEDIUM_DB': str(work / '.medium/world.db'), 'MEDIUM_SEED': str(FIXTURE), 'MEDIUM_CALL_LOG': str(work / '.medium/calls.jsonl')}
    if a.front == 'cli':
        shim = work / 'medium'
        shim.write_text(PY_SHIM.format(real=LEGACY / 'medium') if a.engine == 'python' else RS_SHIM.format(real=BINARY, seed=FIXTURE))
        shim.chmod(0o755)
    env = dict(os.environ)
    for k in ('CLAUDECODE', 'MEDIUM_DB', 'MEDIUM_SEED', 'MEDIUM_CALL_LOG'):
        env.pop(k, None)
    start = time.time()
    try:
        p = subprocess.run(agent_command(agent, TASKS[task], work, a.front, mcp_env), cwd=work, env=env, capture_output=True, text=True, timeout=a.timeout)
        stdout, timed_out = p.stdout, False
    except subprocess.TimeoutExpired as e:
        stdout, timed_out = (e.stdout.decode(errors='replace') if isinstance(e.stdout, bytes) else (e.stdout or '')), True
    elapsed = time.time() - start
    log = work / '.medium/calls.jsonl'
    calls = []
    for line in (log.read_text().splitlines() if log.exists() else []):
        try:
            calls.append(json.loads(line))   # parallel engine calls can interleave a line; skip those
        except ValueError:
            pass
    engine = PythonEngine(work) if a.engine == 'python' else RustEngine(work)
    extra = {}
    try:
        final = engine.world()
        (out_dir / f'{agent}-{task}.world.json').write_text(json.dumps(final))
        extra = CHECKS[task](engine) or {}
        passed, reason = True, ''
    except (AssertionError, ValueError, KeyError, TypeError, ZeroDivisionError) as exc:
        passed, reason = False, f'{type(exc).__name__}: {exc}'
    applies = [c for c in calls if c['verb'] == 'apply']
    row = {'engine': a.engine, 'front': a.front, 'agent': agent, 'task': task, 'passed': passed, 'reason': reason, 'timed_out': timed_out, 'seconds': round(elapsed, 1),
           'engine_calls': len(calls), 'applies': len(applies), 'rejected_applies': sum(not c['ok'] for c in applies), 'failed_calls': sum(not c['ok'] for c in calls),
           'bytes_sent': sum(c['bytes_in'] for c in calls), 'bytes_read': sum(c['bytes_out'] for c in calls), 'verbs': {v: sum(c['verb'] == v for c in calls) for v in sorted({c['verb'] for c in calls})},
           'errors': sorted({c['error'] for c in calls if c.get('error')}), 'tokens': usage_from(agent, stdout), **extra}
    (out_dir / f'{agent}-{task}.agent.txt').write_text(stdout[-200000:])
    shutil.rmtree(work, ignore_errors=True)
    return row


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('label')
    ap.add_argument('--engine', default='rust', choices=['python', 'rust'])
    ap.add_argument('--front', default='cli', choices=['cli', 'mcp'])
    ap.add_argument('--agents', default='claude,codex')
    ap.add_argument('--tasks', default='finance,curve,board')
    ap.add_argument('--instructions')
    ap.add_argument('--timeout', type=int, default=480)
    a = ap.parse_args()
    if not a.instructions:
        a.instructions = str(ROOT / 'legacy/AGENTS.prototype.md' if a.engine == 'python' else ROOT / f'docs/agents/{a.front}.md')
    out_dir = ROOT / 'evals/results' / a.label
    out_dir.mkdir(parents=True, exist_ok=True)
    with open(out_dir / 'summary.jsonl', 'a') as f:
        for task in a.tasks.split(','):
            for agent in a.agents.split(','):
                row = trial(agent, task, a, out_dir)
                f.write(json.dumps(row) + '\n')
                f.flush()
                print(json.dumps(row), flush=True)


if __name__ == '__main__':
    main()
