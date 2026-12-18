"""Two agents, one world, at the same time: Codex and Claude build one CRM together.

    python3 evals/team.py LABEL

Both start in the same folder within a second of each other, with the same request and
complementary roles, and are told to coordinate only through the board. Everything they do is
recorded by the engine: the board, the activity stream, refusals, the final world and pictures.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / 'target/release/medium'
SEED = ROOT / 'worlds/initial.json'

REQUEST = ("Build me a CRM in a new space called crm, to handle all my sales and all my customer tickets in one place: "
           "the sales pipeline with deal stages and values, customers, open support tickets with priority and status, "
           "and headline numbers across both. Use realistic sample data. It should look like a polished commercial product, "
           "and add a way into it from the Observatory.")
ROLES = {
    'codex': "You own the DATA and LOGIC: create the crm space and its page group first, then the states that hold customers, deals and tickets, each with a declared shape, plus the derived totals (also shaped). Claim the parts you build. Watch the board for needs from claude and meet them exactly.",
    'claude': "You own the SCREENS: the panels, tables, pipeline and figures the person sees, inside crm. Claim the groups you build. Do not create the data yourself: post needs on the board for exactly the states and shapes you want, and build against those shapes. If the crm space or its page does not exist yet, post a need for it and check the board again shortly.",
}


def main():
    label = sys.argv[1] if len(sys.argv) > 1 else 'team'
    out = ROOT / 'evals/results/team' / label
    out.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix='medium-team-'))
    (work / '.medium').mkdir()
    shutil.copy(ROOT / 'AGENTS.md', work / 'AGENTS.md')
    (work / 'CLAUDE.md').write_text('@AGENTS.md\n')
    shim = work / 'medium'
    shim.write_text(f'#!/bin/sh\nhere="$(cd "$(dirname "$0")" && pwd)"\nMEDIUM_HOME="$here" MEDIUM_DB="$here/.medium/world.db" MEDIUM_SEED="{SEED}" exec "{BIN}" "$@"\n')
    shim.chmod(0o755)
    env = {k: v for k, v in os.environ.items() if not k.startswith('MEDIUM_') and k != 'CLAUDECODE'}
    subprocess.run([str(shim), 'history', '1'], capture_output=True)
    procs = {}
    for agent, role in ROLES.items():
        other = 'claude' if agent == 'codex' else 'codex'
        prompt = f"{REQUEST}\n\nYou are '{agent}', one of two agents building this at the same time in the same world; the other is '{other}'. {role} Coordinate with {other} only through the board (tell and board), never by guessing. Use '{agent}' as your author name everywhere."
        if agent == 'codex':
            cmd = ['codex', 'exec', '--json', '--skip-git-repo-check', '--ephemeral', '-s', 'workspace-write', '-C', str(work), prompt]
        else:
            cmd = ['claude', '-p', prompt, '--output-format', 'stream-json', '--verbose', '--no-session-persistence', '--strict-mcp-config', '--setting-sources', 'project',
                   '--allowedTools', 'Bash(./medium:*)', 'Bash(echo:*)', 'Bash(cat:*)', 'Bash(printf:*)', 'Bash(sleep:*)', 'Read']
        procs[agent] = (subprocess.Popen(cmd, cwd=work, env=env, stdout=open(out / f'{agent}.jsonl', 'w'), stderr=subprocess.STDOUT), time.time())
    print(f'world: {work}/.medium/world.db', flush=True)
    finished = {}
    while len(finished) < len(procs):
        for agent, (p, t0) in procs.items():
            if agent not in finished and p.poll() is not None:
                finished[agent] = round(time.time() - t0, 1)
                print(f'{agent} finished after {finished[agent]} s (exit {p.returncode})', flush=True)
            elif agent not in finished and time.time() - t0 > 1500:
                p.kill()
                finished[agent] = 'timed out'
        time.sleep(3)

    def engine(*a):
        r = subprocess.run([str(shim), *a], capture_output=True, text=True)
        return r.stdout
    world = engine('world')
    (out / 'world.json').write_text(world)
    stream = json.loads(engine('stream', '2000'))['activity']
    (out / 'stream.json').write_text(json.dumps(stream, indent=1, ensure_ascii=False))
    board = json.loads(engine('board'))
    import sqlite3
    db = sqlite3.connect(work / '.medium/world.db')
    signals = [dict(zip(['id', 'author', 'verb', 'subject', 'entity', 'shape', 'status'], r)) for r in db.execute('select id, author, verb, space, entity, shape, status from signal order by id')]
    (out / 'board.json').write_text(json.dumps(signals, indent=1))
    spaces = json.loads(world)['spaces']
    if 'crm' in spaces:
        engine('see', 'crm', '--width', '1600', '--out', str(out / 'crm.png'))
        audit = json.loads(engine('audit', 'crm') or '{}')
    else:
        audit = {}
    engine('see', 'origin', '--width', '1600', '--out', str(out / 'origin.png'))
    count = lambda **k: sum(all(r.get(a) == b for a, b in k.items()) for r in stream)
    summary = {
        'seconds': finished, 'crm_built': 'crm' in spaces, 'crm_entities': len(spaces.get('crm', {})),
        'shaped_states': sum('shape' in n for n in spaces.get('crm', {}).values()),
        'board': {v: sum(s['verb'] == v for s in signals) for v in ('claim', 'release', 'need', 'done')},
        'needs_met': sum(s['verb'] == 'need' and s['status'] == 'met' for s in signals), 'needs_open': sum(s['verb'] == 'need' and s['status'] == 'open' for s in signals),
        'built': {a: count(author=a, kind='built') for a in ROLES}, 'refused': {a: [r['text'][:140] for r in stream if r['author'] == a and r['kind'] == 'refused'] for a in ROLES},
        'audit_problems': audit.get('problems'), 'revision': json.loads(engine('history', '1'))['revision'],
    }
    (out / 'summary.json').write_text(json.dumps(summary, indent=1, ensure_ascii=False))
    print(json.dumps(summary, ensure_ascii=False), flush=True)


if __name__ == '__main__':
    main()
