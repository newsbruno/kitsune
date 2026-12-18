"""A scripted performance: three participants build in one world at the same time.

    ./demo            (opens the window on a fresh world and starts this)

This is choreography, not intelligence. Every step is an ordinary batch through `./medium apply`,
authored under three made-up names, so that anyone can see what several agents working in one
world looks like without spending any agent quota. For real agents, see README.md.
"""
import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BIN = str(ROOT / 'target/release/medium')
ENV = dict(os.environ)
LOCK = threading.Lock()


def call(*a, data=None):
    p = subprocess.run([BIN, *a], input=json.dumps(data) if data else None, capture_output=True, text=True, env=ENV)
    if p.returncode:
        print(f'  ! {a[0]}: {p.stderr.strip()[:200]}', file=sys.stderr)
        return None
    return json.loads(p.stdout) if p.stdout.startswith('{') else p.stdout


def act(who, space, intent, ops=None, propose=False, pause=1.2):
    call('presence', who, space, intent)
    time.sleep(pause * 0.45)
    if ops:
        with LOCK:
            req = {'base': call('history', '1')['revision'], 'author': who, 'ops': ops}
            if propose:
                req['propose'] = True
            call('apply', data=req)
    time.sleep(pause * 0.55)


def ref(i, f='value'):
    return ['@', i, f]


def var(n):
    return ['var', n]


def text(s, x, y, size=13, color=('ink',), **kw):
    return dict(kind='text', text=s, x=x, y=y, size=size, color=list(color), **kw)


def header(space, title, subtitle):
    c = lambda i, n: dict(op='create', space=space, id=i, node=n)
    return [dict(op='space', space=space), c('back', text('←  Observatory', 56, 30, 12, ('ink3',), action=['go', 'origin'])),
            c('title', text(title, 56, 52, 24, weight=560)), c('subtitle', text(subtitle, 56, 88, 13, ('ink2',)))]


def use(space, part, i, x, y, **args):
    return dict(op='use', space=space, name=part, id=i, x=x, y=y, args=args)


def card(space, i, x, y, w, h, title=''):
    return use(space, 'card', i, x, y, w=w, h=h, title=title)


SLOT = lambda k: 56 + k * 160   # five cards across the Observatory


def door(space, k, name, kind, tone):
    x = SLOT(k)
    c = lambda i, n: dict(op='create', space='origin', id=f'{space}_{i}', node=n)
    return [c('card', dict(kind='rect', x=x, y=290, w=148, h=150, radius=12, fill=['surface'], color=['line'], width=1)),
            c('door', dict(kind='portal', space=space, x=x + 8, y=298, w=132, h=79, radius=6)),
            c('name', text(name, x + 12, 390, 12.5, weight=560, action=['go', space])),
            c('kind', text(kind, x + 136, 392, 10, (tone,), align='right', weight=520)),
            c('tie', dict(kind='link', **{'from': 'hub', 'to': f'{space}_card'}, color=['line'], width=1))]


def sol():
    """Makes room on the Observatory for what the others are about to bring."""
    act('sol', 'origin', 'making room for two more spaces', pause=1.6)
    for k, s in enumerate(['plan', 'orbit', 'studio']):
        x = SLOT(k)
        p = lambda i, **f: dict(op='patch', space='origin', id=f'{s}_{i}', fields=f)
        act('sol', 'origin', f'moving {s}', [p('card', x=x, w=148, h=150), p('door', x=x + 8, y=298, w=132, h=79), p('name', x=x + 12, y=390, size=12.5),
                                              p('kind', x=x + 136, y=392, size=10), dict(op='delete', space='origin', id=f'{s}_desc')], pause=1.0)
    act('sol', 'origin', 'tidying the footer', [dict(op='patch', space='origin', id='invite', fields={'y': 470})], pause=1.0)
    time.sleep(9)
    act('sol', 'origin', 'updating the welcome line', [dict(op='patch', space='origin', id='lede2', fields={'text': 'Five spaces now. Step inside any of them, or ask for a sixth.'})], pause=1.4)


def ada():
    """Builds a team-pulse space: a week of work at a glance."""
    S = 'pulse'
    c = lambda i, n: dict(op='create', space=S, id=i, node=n)
    time.sleep(2.2)
    act('ada', 'origin', 'starting a Team pulse space', header(S, 'Team pulse', 'One week of work at a glance.'))
    act('ada', S, 'adding the week', [c('week', dict(kind='state', value=['list', 12, 18, 9, 22, 31, 27, 14], label='commits per day, Monday first')),
                                      card(S, 'c_week', 56, 128, 380, 212, 'Commits this week'), use(S, 'bars', 'chart', 80, 176, values=ref('week'), w=332, h=120, tone=['blue'])]
        + [c(f'd{i}', text(d, 80 + 332 / 7 * (i + 0.5), 304, 11, ('ink3',), align='center')) for i, d in enumerate('MTWTFSS')])
    act('ada', S, 'summing it up', [card(S, 'c_sum', 452, 128, 188, 100), use(S, 'stat', 'sum', 472, 146, label='This week', value=['sum', ref('week')]),
                                   card(S, 'c_top', 656, 128, 188, 100), use(S, 'stat', 'top', 676, 146, label='Busiest day', value=['peak', ref('week')], tone=['blue'])])
    act('ada', S, 'adding a status', [card(S, 'c_state', 452, 244, 392, 96, 'Status'),
                                     use(S, 'chip', 'state', 472, 284, label=['if', ['ge', ['sum', ref('week')], 100], 'On track', 'Behind'], tone=['if', ['ge', ['sum', ref('week')], 100], ['good'], ['warn']]),
                                     c('note', text(['cat', ['sum', ref('week')], ' commits against a goal of 100'], 580, 287, 12.5, ('ink2',)))])
    act('ada', 'origin', 'bringing Team pulse to the Observatory', door(S, 3, 'Team pulse', 'live', 'blue'))
    act('ada', S, 'done — Team pulse is ready', pause=1.0)


def lin():
    """Builds a runway space, then asks before touching a protected one."""
    S = 'runway'
    c = lambda i, n: dict(op='create', space=S, id=i, node=n)
    months = ['/', ref('cash.value'), ['max', 1, ref('burn.value')]]
    low = ['lt', months, 6]
    time.sleep(3.0)
    act('lin', 'origin', 'starting a Runway space', header(S, 'Runway', 'How long the money lasts. Drag either slider.'))
    act('lin', S, 'adding the two inputs', [card(S, 'inputs', 56, 128, 268, 212, 'Inputs'),
                                           use(S, 'slider', 'cash', 80, 174, name='Cash in the bank · $', value=400000, min=0, max=1000000, step=10000),
                                           use(S, 'slider', 'burn', 80, 244, name='Net burn / month · $', value=45000, min=0, max=200000, step=1000)])
    act('lin', S, 'working out the months', [card(S, 'c_m', 340, 128, 244, 100), use(S, 'stat', 'left', 360, 146, label='Months left', value=['round', months, 1], tone=['if', low, ['coral'], ['ink']]),
                                            card(S, 'c_s', 600, 128, 244, 100), use(S, 'chip', 'state', 620, 166, label=['if', low, 'Raise soon', 'Comfortable'], tone=['if', low, ['coral'], ['good']])])
    act('lin', S, 'drawing the cash curve', [card(S, 'c_curve', 340, 244, 504, 224, 'Cash, month by month'),
                                            use(S, 'spark', 'curve', 364, 290, values=['map', ['range', 0, 19], 'm', ['max', 0, ['-', ref('cash.value'), ['*', ref('burn.value'), var('m')]]]], w=456, h=130, tone=['ink']),
                                            c('from', text('Today', 364, 444, 11, ('ink3',))), c('to', text('Month 18', 820, 444, 11, ('ink3',), align='right'))])
    act('lin', 'origin', 'bringing Runway to the Observatory', door(S, 4, 'Runway', 'model', 'good'))
    act('lin', 'plan', 'suggesting a change to Capital', [dict(op='patch', space='plan', id='hires.value', fields={'value': 4})], propose=True, pause=1.6)
    act('lin', 'plan', 'waiting for your decision on Capital', pause=1.0)


if __name__ == '__main__':
    time.sleep(float(os.environ.get('SHOWCASE_DELAY', '2.5')))
    call('policy', 'plan', 'ask')          # the person has protected Capital: changes there need approval
    threads = [threading.Thread(target=f) for f in (sol, ada, lin)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    print('The performance is over. One proposal is waiting for you: accept or reject it in the window.')
