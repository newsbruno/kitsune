#!/usr/bin/python3 -I
"""A stand-in for the agent's command line. It answers the engine's own prompts (plan, one region, critic)
from a scripted application, at a chosen pace, so a build can be filmed without spending any quota."""
import json, os, re, sys, time
app = json.load(open(os.environ['SIM_APP']))
pace = float(os.environ.get('SIM_PACE', '1'))
args = sys.argv[1:]
prompt = args[args.index('-p') + 1] if '-p' in args else ''
log = os.environ.get('SIM_LOG')
def say(text):
    print(json.dumps({'type': 'stream_event', 'event': {'delta': {'type': 'text_delta', 'text': text}}}), flush=True)
def stream(text, seconds):
    n = max(1, min(40, len(text) // 60))
    step = max(1, len(text) // n)
    for i in range(0, len(text), step):
        say(text[i:i + step])
        time.sleep(seconds * pace / n)
if 'apps' in app:
    app = next((a for a in app['apps'] if a['request'] in prompt), app['apps'][0])
kind, answer, seconds = 'other', '{}', 0.2
if prompt.startswith('You plan;'):
    kind, answer, seconds = 'plan', json.dumps(app['plan'], separators=(',', ':'), ensure_ascii=False), app.get('plan_seconds', 3.0)
elif 'building one region' in prompt:
    region = re.search(r"Your region: '([^']+)'", prompt).group(1)
    kind = 'region ' + region
    answer = json.dumps(app['regions'].get(region, []), separators=(',', ':'), ensure_ascii=False)
    seconds = app.get('seconds', {}).get(region, 2.5)
elif 'You are the critic' in prompt:
    kind, answer = 'critic', json.dumps({'done': True, 'verdict': '', 'missing': [], 'improve': [], 'ops_json': '[]'})
if log:
    with open(log, 'a') as f:
        f.write(kind + '\n')
        tail = prompt[-900:]
        if kind.startswith('region') and not tail.rstrip().endswith('strip and newest_last.') and not tail.rstrip().endswith('(ids starting with ph_).'):
            m = prompt.find('Answer with ONLY the operations')
            f.write('   REPAIR: ' + prompt[max(0, m - 500):m].replace(chr(10), ' ') + chr(10))
stream(answer, seconds)
print(json.dumps({'type': 'result', 'result': answer, 'structured_output': json.loads(answer) if kind == 'critic' else None}), flush=True)
