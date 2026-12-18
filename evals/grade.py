"""Grades a built application by using it, against the checklist of its request.

    cargo build --release -p medium-store --example use_app
    python3 evals/grade.py RESULT_FOLDER...        # folders made by evals/cost.py

One Codex run per application. The grader works on a copy of the application's world through a driver that
only presses what is showing and types where a person could (crates/store/examples/use_app.rs), so a feature
that is stored but cannot be reached does not count. It is not told which engine or settings built what it
grades. Writes grade.json beside the result.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = {'type': 'object', 'additionalProperties': False, 'required': ['items', 'look', 'look_why', 'worst'], 'properties': {
    'items': {'type': 'array', 'items': {'type': 'object', 'additionalProperties': False, 'required': ['n', 'works', 'evidence'], 'properties': {
        'n': {'type': 'integer'}, 'works': {'type': 'string', 'enum': ['yes', 'partly', 'no']}, 'evidence': {'type': 'string'}}}},
    'look': {'type': 'integer'}, 'look_why': {'type': 'string'}, 'worst': {'type': 'string'}}}


def grade(folder):
    result = json.loads((folder / 'engine.result.json').read_text())
    space = result['engine'].get('space')
    checklist = (ROOT / f"evals/checklists/{result['brief']}.txt").read_text()
    work = Path(tempfile.mkdtemp(prefix='app-check-'))
    try:
        shutil.copy(folder / 'engine/world.db', work / 'data.db')
        for side in ('-wal', '-shm'):
            if (folder / f'engine/world.db{side}').exists():
                shutil.copy(folder / f'engine/world.db{side}', work / f'data.db{side}')
                shutil.copy(folder / f'engine/world.db{side}', work / f'fresh.db{side}')
        shutil.copy(folder / 'engine/world.db', work / 'fresh.db')
        driver, engine = ROOT / 'target/release/examples/use_app', ROOT / 'target/release/medium'
        app = work / 'app'
        app.write_text(f'#!/bin/sh\ncd "$(dirname "$0")"\nif [ "$1" = picture ]; then MEDIUM_HOME="$PWD" MEDIUM_DB="$PWD/data.db" "{engine}" see {space} --window 1280x800 --width 1280 --out "$PWD/now.png" >/dev/null && echo now.png; exit; fi\nexec "{driver}" "$PWD/data.db" {space} "$@"\n')
        app.chmod(0o755)
        env = {k: v for k, v in os.environ.items() if not k.startswith('MEDIUM_') and k != 'CLAUDECODE'}
        world = json.loads((folder / 'engine.world.json').read_text())['spaces'][space]
        shape = world.get('screen', {}).get('shape', [])
        shots = []
        for i, s in enumerate(shape[1:6] if shape[:1] == ['one'] else [None]):
            out = work / f'screen{i}.png'
            cmd = [str(engine), 'see', space, '--window', '1280x800', '--width', '1280', '--out', str(out)] + (['--screen', s] if s else [])
            subprocess.run(cmd, env={**env, 'MEDIUM_HOME': str(work), 'MEDIUM_DB': str(work / 'fresh.db')}, capture_output=True)
            if out.exists():
                shots.append(out)
        (work / 'schema.json').write_text(json.dumps(SCHEMA))
        prompt = f"""You test a finished business application by using it, strictly and fairly. The attached pictures are its screens as it opens. You use it with these commands, in this folder:
./app screen            what is showing now: words, [id] PRESS controls, [id] TYPE HERE boxes
./app press ID          press a control that is showing; prints what changed on the screen
./app type ID "text"    type into a box that is showing (replaces what is there)
./app picture           writes now.png, a picture of the application as it is now
You may chain commands with && to save time. Do not read or change any other file; judge only what a person can see and do. The application keeps its data between commands, as if closed and reopened each time. Today is the date it shows as today.

Check every line of this list by really doing it: press the controls, submit the forms, then look whether the lists and the numbers followed. "yes" only when you did it or saw it and it was right; "partly" when some of it works; "no" when it is missing, unreachable or wrong. Numbers must be arithmetically right. Evidence: one short sentence of what you did and saw.

{checklist}
Then, from the pictures: look, from 1 to 10, how close it looks to a polished commercial product (5 is a decent internal tool, 8 is software people pay for), look_why in one sentence, and worst, the one thing that would annoy a person who uses it every day."""
        cmd = ['codex', 'exec', '--json', '--skip-git-repo-check', '--ephemeral', '--ignore-user-config', '-s', 'workspace-write', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort="medium"', '-C', str(work), '--output-schema', str(work / 'schema.json'), '-o', str(work / 'answer.json'), prompt]
        for s in shots:
            cmd += ['-i', str(s)]
        with open(folder / 'grade.log', 'w') as log:
            subprocess.run(['nice', '-n', '10', *cmd], cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log, timeout=2400)
        g = json.loads((work / 'answer.json').read_text())
        lines = checklist.strip().splitlines()
        by = {i['n']: i for i in g['items']}
        g['of'] = len(lines)
        g['score'] = sum({'yes': 1, 'partly': 0.5}.get(by.get(n, {}).get('works'), 0) for n in range(1, len(lines) + 1))
        (folder / 'grade.json').write_text(json.dumps(g, indent=1))
        bad = [f"{n} {by.get(n, {}).get('works', 'unanswered')}: {by.get(n, {}).get('evidence', '')}" for n in range(1, len(lines) + 1) if by.get(n, {}).get('works') != 'yes']
        print(f"{folder.name}: {g['score']:g} of {g['of']}, looks {g['look']}/10\n  " + '\n  '.join(bad), flush=True)
    finally:
        shutil.rmtree(work, ignore_errors=True)


for f in sys.argv[1:]:
    f = Path(f)
    if (f / 'grade.json').exists():
        print(f.name, 'already graded')
    else:
        grade(f)
