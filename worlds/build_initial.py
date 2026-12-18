"""Authors the starter world as ordinary operations and writes worlds/initial.json.

    python3 worlds/build_initial.py [path/to/medium]

Nothing here is special to the engine: it is the vocabulary an agent uses, applied through
the same `apply` verb to an empty world, then dumped. The look is not in the engine either:
it is a set of theme functions and parts in the world's library, which anyone can redefine.
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BIN = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / 'target/release/medium')

THEME = [  # name, colour, what it is for. Meridian's Night, tuned to Tribe's tokens (its Paper in the light theme); a space can hold states theme.<name> to change any of them.
    ('bg', '#06141b', 'the field everything sits on'),
    ('surface', '#0b1c24', 'cards and panels'),
    ('raised', '#11252e', 'things on top of a surface'),
    ('line', '#1b2f39', 'hairline borders and rules'),
    ('track', '#243841', 'empty tracks and quiet marks'),
    ('ink', '#fafaf8', 'primary text and marks'),
    ('ink2', '#a3afb5', 'secondary text'),
    ('ink3', '#6b7a82', 'captions and hints'),
    ('accent', '#ff7c0f', 'the one highlight colour'),
    ('blue', '#65d9ee', 'agents, information, links'),
    ('coral', '#f2846f', 'needs attention, negative'),
    ('good', '#5fcfa6', 'positive, done'),
    ('warn', '#fede59', 'waiting, in progress'),
]
LIGHT = {'bg': '#fafaf8', 'surface': '#f4f4f2', 'raised': '#ebebe2', 'line': '#e2e1d9', 'track': '#c7bdb2', 'ink': '#06141b', 'ink2': '#4f5b61', 'ink3': '#8a8276', 'accent': '#d9620a', 'blue': '#0a87ad', 'coral': '#b93a26', 'good': '#1d7a55', 'warn': '#7c6503'}  # Meridian's Paper


def ref(i, f='value'):
    return ['@', i, f]


def var(n):
    return ['var', n]


def text(s, x, y, size=13, color=('ink',), **kw):
    return dict(kind='text', text=s, x=x, y=y, size=size, color=list(color), **kw)


def create(space, i, node):
    return dict(op='create', space=space, id=i, node=node)


def header(space, title, subtitle):
    return [create(space, 'back', text('←  Observatory', 56, 30, 12, ('ink3',), action=['go', 'origin'])),
            create(space, 'title', text(title, 56, 52, 24, weight=560)),
            create(space, 'subtitle', text(subtitle, 56, 88, 13, ('ink2',)))]


def place(space, part, i, x, y, **args):
    return dict(op='use', space=space, name=part, id=i, x=x, y=y, args=args)


def card(space, i, x, y, w, h, title=''):
    return place(space, 'card', i, x, y, w=w, h=h, title=title)


batches = []

# ---- vocabulary: a theme and a few helpers ----
batches.append([dict(op='define', name=n, description=f'theme colour: {d}', params=[], body=c) for n, c, d in THEME] + [
    dict(op='define', name='clamp', description='x limited to the range lo..hi', params=['x', 'lo', 'hi'], body=['max', var('lo'), ['min', var('hi'), var('x')]],
         tests=[dict(args=[5, 0, 3], expect=3), dict(args=[-1, 0, 3], expect=0)]),
    dict(op='define', name='lerp', description='from a to b by t in 0..1', params=['a', 'b', 't'], body=['+', var('a'), ['*', ['-', var('b'), var('a')], var('t')]],
         tests=[dict(args=[0, 10, 0.5], expect=5)]),
    dict(op='define', name='snap', description='x rounded to the nearest multiple of step', params=['x', 'step'], body=['*', ['round', ['/', var('x'), var('step')]], var('step')],
         tests=[dict(args=[17, 5], expect=15)]),
    dict(op='define', name='money', description='a number as whole dollars, e.g. $12,500', params=['x'], body=['cat', ['if', ['lt', var('x'), 0], '−$', '$'], ['fmt', ['abs', var('x')], 0]],
         tests=[dict(args=[12500], expect='$12,500'), dict(args=[-40], expect='−$40')]),
    dict(op='define', name='peak', description='largest number in a list (0 for an empty list)', params=['xs'], body=['reduce', var('xs'), 0, 'm', 'v', ['max', var('m'), var('v')]],
         tests=[dict(args=[['list', 3, 9, 4]], expect=9)]),
    dict(op='define', name='low', description='smallest number in a list', params=['xs'], body=['reduce', var('xs'), ['get', var('xs'), 0], 'm', 'v', ['min', var('m'), var('v')]],
         tests=[dict(args=[['list', 3, 9, 4]], expect=3)]),
])

# ---- the workshop: parts are built here from ordinary objects, then registered ----
W = 'workshop'
ops = [dict(op='space', space=W), *header(W, 'Workshop', 'Every part below is made of ordinary objects, then registered. Redefine a theme colour and the whole world follows.')]


def part(group, x, y, members, name, description, params, **root):
    out = [create(W, group, dict(kind='group', x=x, y=y, **root))]
    for k, node in members:
        out.append(create(W, f'{group}.{k}', dict(node, **{'in': group})))
    out.append(dict(op='register', space=W, id=group, name=name, description=description, params=[f'{group}.{p}' for p in params]))
    return out


g = 'card'
ops += part(g, 56, 128, [
    ('w', dict(kind='state', value=260)), ('h', dict(kind='state', value=150)), ('title', dict(kind='state', value='', label='leave empty for no title')),
    ('back', dict(kind='rect', x=0, y=0, w=ref(f'{g}.w'), h=ref(f'{g}.h'), radius=12, fill=['surface'], color=['line'], width=1)),
    ('label', text(ref(f'{g}.title'), 18, 15, 11.5, ('ink3',), weight=520)),
], 'card', 'A panel: rounded surface with a hairline border and a small title. Place it first, then put content on top of it. Params: w, h, title.', ['w', 'h', 'title'])

g = 'slider'
ratio = ['clamp', ['/', ['-', ref(f'{g}.value'), ref(f'{g}.min')], ['max', 1e-9, ['-', ref(f'{g}.max'), ref(f'{g}.min')]]], 0, 1]
ops += part(g, 76, 178, [
    ('value', dict(kind='state', value=40, label='read from outside as <id>.value')), ('min', dict(kind='state', value=0)), ('max', dict(kind='state', value=100)),
    ('step', dict(kind='state', value=1)), ('name', dict(kind='state', value='Amount')),
    ('label', text(ref(f'{g}.name'), 0, 0, 12.5, ('ink2',))),
    ('read', text(['fmt', ref(f'{g}.value'), ['if', ['lt', ref(f'{g}.step'), 1], 2, 0]], 220, 0, 12.5, font='mono', align='right', edit=f'{g}.value', label='click to type a value')),
    ('track', dict(kind='rect', x=0, y=25, w=220, h=3, radius=1.5, color=['track'])),
    ('fill', dict(kind='rect', x=0, y=25, w=['*', 220, ratio], h=3, radius=1.5, color=['ink'])),
    ('knob', dict(kind='ellipse', x=['-', ['*', 220, ratio], 6], y=20.5, w=12, h=12, color=['ink'])),
    ('grab', dict(kind='rect', x=-6, y=14, w=232, h=25, color='#00000000', label='drag anywhere along the track',
                  drag=['set', f'{g}.value', ['clamp', ['snap', ['lerp', ref(f'{g}.min'), ref(f'{g}.max'), ['/', ['-', ['pointer', 'x'], 6], 220]], ref(f'{g}.step')], ref(f'{g}.min'), ref(f'{g}.max')]])),
], 'slider', 'A labelled slider 220 wide and 40 tall: drag along the track, or click the number to type. Read the result as <id>.value. Params: value, min, max, step, name.',
    ['value', 'min', 'max', 'step', 'name'])

g = 'chip'
ops += part(g, 76, 238, [
    ('label', dict(kind='state', value='Running')), ('tone', dict(kind='state', value=['blue'], label='a six-digit theme colour')),
    ('dot', dict(kind='ellipse', w=6, h=6, color=ref(f'{g}.tone'))),
    ('text', text(ref(f'{g}.label'), 0, 0, 11, color=ref(f'{g}.tone'), weight=520)),
], 'chip', 'A small status pill with a dot that fits its label exactly. Params: label, tone (a six-digit colour such as ["good"], ["warn"], ["coral"], ["blue"]). Place it in a row or column with fields {"in": ...}, or freely with x and y.', ['label', 'tone'],
    layout='row', gap=6, pad=5, align='center', radius=11, fill=['cat', ref(f'{g}.tone'), '24'])

g = 'spark'
n = ['len', ref(f'{g}.values')]
span = ['max', 1e-9, ['-', ['peak', ref(f'{g}.values')], ['low', ref(f'{g}.values')]]]
ops += part(g, 356, 250, [
    ('values', dict(kind='state', value=['list', 3, 4, 3.5, 5, 6, 5.5, 7, 9, 8.5, 11])), ('w', dict(kind='state', value=220)), ('h', dict(kind='state', value=60)), ('tone', dict(kind='state', value=['ink'])),
    ('line', dict(kind='path', x=0, y=0, color=ref(f'{g}.tone'), width=2,
                  points=['map', ['range', n], 'i', ['list', ['*', ref(f'{g}.w'), ['/', var('i'), ['max', 1, ['-', n, 1]]]],
                                                     ['*', ref(f'{g}.h'), ['-', 1, ['/', ['-', ['get', ref(f'{g}.values'), var('i')], ['low', ref(f'{g}.values')]], span]]]]])),
], 'spark', 'A line through a list of numbers, scaled to fit w by h (lowest value at the bottom). Params: values (a list), w, h, tone.', ['values', 'w', 'h', 'tone'])

g = 'bars'
n = ['len', ref(f'{g}.values')]
slot = ['/', ref(f'{g}.w'), ['max', 1, n]]
top = ['*', ref(f'{g}.h'), ['-', 1, ['/', ['max', 0, ['get', ref(f'{g}.values'), var('i')]], ['max', 1e-9, ['peak', ref(f'{g}.values')]]]]]
x0, x1 = ['+', ['*', slot, var('i')], ['*', slot, 0.14]], ['+', ['*', slot, var('i')], ['*', slot, 0.86]]
ops += part(g, 604, 250, [
    ('values', dict(kind='state', value=['list', 4, 7, 5, 9, 12, 8, 6])), ('w', dict(kind='state', value=220)), ('h', dict(kind='state', value=60)), ('tone', dict(kind='state', value=['blue'])),
    ('shape', dict(kind='path', x=0, y=0, closed=True, width=0.5, color=ref(f'{g}.tone'), fill=ref(f'{g}.tone'),
                   points=['reduce', ['range', n], ['list'], 'acc', 'i', ['concat', var('acc'), ['list', ['list', x0, ref(f'{g}.h')], ['list', x0, top], ['list', x1, top], ['list', x1, ref(f'{g}.h')]]]])),
], 'bars', 'A bar for each number in a list, scaled to fit w by h from zero. Params: values (a list of non-negative numbers), w, h, tone.', ['values', 'w', 'h', 'tone'])

ops += [create(W, 'cap_a', text('card · slider · chip', 56, 292, 11.5, ('ink3',))),
        create(W, 'cap_c', text('spark', 356, 228, 11.5, ('ink3',))), create(W, 'cap_d', text('bars', 604, 228, 11.5, ('ink3',))),
        create(W, 'theme_label', text('Theme', 56, 356, 11.5, ('ink3',), weight=520))]
for k, (name, colour, _) in enumerate(THEME):
    x = 56 + (k % 7) * 114
    y = 380 + (k // 7) * 44
    ops += [create(W, f'sw_{name}', dict(kind='rect', x=x, y=y, w=22, h=22, radius=6, fill=[name], color=['line'], width=1)),
            create(W, f'sw_{name}_t', text(name, x + 30, y + 4, 11.5, ('ink2',), font='mono'))]
batches.append(ops)


def slider(space, i, x, y, name, value, lo, hi, step, **fields):
    op = place(space, 'slider', i, x, y, value=value, min=lo, max=hi, step=step, name=name)
    if fields:
        op['fields'] = fields
    return op


def within(parent, **node):
    return dict(node, **{'in': parent})


def panel(parent, **extra):
    """A card: a column that draws itself as a surface and fits what it holds."""
    return within(parent, **dict(dict(kind='group', layout='column', pad=20, gap=12, fill=['surface'], color=['line'], radius=12, width=1), **extra))


def page(space, title, subtitle, chip=None):
    """The frame every space shares: one column, 788 wide, that everything else goes into."""
    out = [dict(op='space', space=space),
           create(space, 'page', dict(kind='group', x=56, y=26, w=788, layout='column', gap=14)),
           create(space, 'back', within('page', **text('←  Observatory', 0, 0, 12, ('ink3',), action=['go', 'origin']))),
           create(space, 'head', within('page', kind='group', layout='row', gap=14, align='center')),
           create(space, 'title', within('head', **text(title, 0, 0, 24, weight=560)))]
    if chip:
        out.append(dict(op='use', space=space, name='chip', id='state', x=0, y=0, args=chip, fields={'in': 'head'}))
    out.append(create(space, 'subtitle', within('page', **text(subtitle, 0, 0, 13, ('ink2',)))))
    return out


# ---- the kit: parts that lay themselves out ----
K = 'kit'
ops = page(K, 'Kit', 'Parts built on layout: they fit their content and drop into any row or column. Use them with fields {"in": ...}.')


def kit_part(group, members, name, description, params, root, holder):
    out = [create(K, group, dict(kind='group', **root, **{'in': holder}))]
    for k, node in members:
        node = dict(node)
        node['in'] = f'{group}.{node["in"]}' if 'in' in node else group
        out.append(create(K, f'{group}.{k}', node))
    out.append(dict(op='register', space=K, id=group, name=name, description=description, params=[f'{group}.{p}' for p in params]))
    return out


ops += [create(K, 'r1', within('page', kind='group', layout='row', gap=16)), create(K, 'r2', within('page', kind='group', layout='row', gap=16, align='start'))]
for holder in ('p_stat', 'p_field', 'p_seg'):
    ops.append(create(K, holder, panel('r1', grow=1)))
ops.append(create(K, 'p_chart', panel('r2', grow=2)))
ops.append(create(K, 'p_toggle', panel('r2', grow=1)))

g = 'stat'
ops += kit_part(g, [
    ('label', dict(kind='state', value='Monthly surplus')), ('value', dict(kind='state', value='$30,000')), ('tone', dict(kind='state', value=['ink'])), ('note', dict(kind='state', value='')),
    ('caption', text(ref(f'{g}.label'), 0, 0, 11.5, ('ink3',), weight=520)),
    ('figure', text(ref(f'{g}.value'), 0, 0, 30, color=ref(f'{g}.tone'), weight=520)),
    ('foot', text(ref(f'{g}.note'), 0, 0, 12, ('ink2',))),
], 'stat', 'One headline figure with a caption above and an optional note below. Params: label, value (text or number), tone (colour of the figure), note.', ['label', 'value', 'tone', 'note'],
    dict(layout='column', gap=6), 'p_stat')

g = 'field'
ops += kit_part(g, [
    ('label', dict(kind='state', value='Company name')), ('value', dict(kind='state', value='Acme Cloud', label='read from outside as <id>.value')),
    ('caption', text(ref(f'{g}.label'), 0, 0, 11.5, ('ink3',), weight=520)),
    ('box', dict(kind='group', layout='row', pad=10, fill=['raised'], color=['line'], radius=8, width=1)),
    ('text', dict(text(ref(f'{g}.value'), 0, 0, 13.5, edit=f'{g}.value', label='click to type'), **{'in': 'box'})),
], 'field', 'A labelled input: click the box and type. Read the result as <id>.value. Params: label, value (text or a number).', ['label', 'value'],
    dict(layout='column', gap=6), 'p_field')

g = 'segmented'
ops += kit_part(g, [
    ('options', dict(kind='state', value=['list', 'Monthly', 'Yearly', 'Lifetime'])), ('selected', dict(kind='state', value=0, label='index of the chosen option; read as <id>.selected')),
    ('opt', dict(kind='group', layout='row', pad=7, radius=7, each=ref(f'{g}.options'), fill=['if', ['eq', ref(f'{g}.selected'), ['index']], ['surface'], '#00000000'], action=['set', f'{g}.selected', ['index']])),
    ('name', dict(text(['item'], 0, 0, 12.5, color=['if', ['eq', ref(f'{g}.selected'), ['index']], ['ink'], ['ink2']], weight=520), **{'in': 'opt'})),
], 'segmented', 'A row of options where one is chosen. Read the choice as <id>.selected (an index). Params: options (a list of text), selected.', ['options', 'selected'],
    dict(layout='row', gap=3, pad=3, fill=['raised'], radius=10), 'p_seg')

g = 'toggle'
on = ref(f'{g}.on')
ops += kit_part(g, [
    ('on', dict(kind='state', value=1, label='1 or 0; read as <id>.on')), ('label', dict(kind='state', value='Email me a weekly summary')),
    ('switch', dict(kind='group', w=34, h=20)),
    ('track', dict(kind='rect', x=0, y=0, w=34, h=20, radius=10, color=['if', on, ['good'], ['track']], **{'in': 'switch'})),
    ('knob', dict(kind='ellipse', x=['if', on, 16, 2], y=2, w=16, h=16, color=['ink'], **{'in': 'switch'})),
    ('hit', dict(kind='rect', x=-4, y=-4, w=42, h=28, color='#00000000', action=['set', f'{g}.on', ['-', 1, on]], label='click to switch', **{'in': 'switch'})),
    ('text', text(ref(f'{g}.label'), 0, 0, 13, ('ink',))),
], 'toggle', 'A switch with a label. Read it as <id>.on (1 or 0). Params: on, label.', ['on', 'label'],
    dict(layout='row', gap=10, align='center'), 'p_toggle')

g = 'chart'
vals, w_, h_ = ref(f'{g}.values'), ref(f'{g}.w'), ref(f'{g}.h')
n = ['len', vals]
top = ['max', 1e-9, ['peak', vals]]
PW = ['-', w_, 52]
ops += kit_part(g, [
    ('values', dict(kind='state', value=['list', 22, 26, 24, 31, 38, 35, 44, 52, 49, 61, 70, 78])),
    ('labels', dict(kind='state', value=['list', 'Jan', 'Mar', 'May', 'Jul', 'Sep', 'Nov'], label='a few labels spread evenly under the plot')),
    ('w', dict(kind='state', value=440)), ('h', dict(kind='state', value=130)), ('tone', dict(kind='state', value=['accent'])),
    ('body', dict(kind='group', layout='row', gap=8)),
    ('scale', dict(kind='group', w=44, h=h_, **{'in': 'body'})),
    ('mark', dict(kind='group', each=['range', 3], **{'in': 'scale'})),
    ('mark_t', dict(text(['fmt', ['*', top, ['-', 1, ['/', ['index'], 3]]], 0], 44, ['-', ['*', ['/', h_, 3], ['index']], 6], 10, ('ink3',), font='mono', align='right'), **{'in': 'mark'})),
    ('plot', dict(kind='group', w=PW, h=h_, **{'in': 'body'})),
    ('rule', dict(kind='group', each=['range', 4], **{'in': 'plot'})),
    ('rule_l', dict(kind='line', x=0, y=['*', ['/', h_, 3], ['index']], w=PW, h=0, color=['line'], width=1, dash=4, **{'in': 'rule'})),
    ('line', dict(kind='path', smooth=True, width=2.2, color=ref(f'{g}.tone'), baseline=h_, shade=['list', ['cat', ref(f'{g}.tone'), '4d'], ['cat', ref(f'{g}.tone'), '00']],
                  points=['map', ['range', n], 'i', ['list', ['*', PW, ['/', ['var', 'i'], ['max', 1, ['-', n, 1]]]], ['*', h_, ['-', 1, ['/', ['get', vals, ['var', 'i']], top]]]]], **{'in': 'plot'})),
    ('axis', dict(kind='group', layout='row', justify='between', w=PW, x=52)),
    ('tick', dict(kind='group', layout='row', each=ref(f'{g}.labels'), **{'in': 'axis'})),
    ('tick_t', dict(text(['item'], 0, 0, 10.5, ('ink3',)), **{'in': 'tick'})),
], 'chart', 'A smooth area chart from zero, w wide in all: a value scale on the left, dashed grid lines, and a row of labels underneath. Params: values (a list of non-negative numbers), labels (a few texts), w, h, tone (a six-digit colour).',
    ['values', 'labels', 'w', 'h', 'tone'], dict(layout='column', gap=8, align='start'), 'p_chart')
ops.append(create(W, 'kit_door', text('Kit  ↗', 844, 30, 12, ('ink3',), align='right', action=['go', 'kit'], label='parts built on layout')))
batches.append(ops)

# ---- the gallery: whole sections as data-driven capabilities, each one `use` with typed params ----
G = 'gallery'
TRANSPARENT = '#00000000'


def gx(i, node):
    return create(G, i, node)


def reg(group, name, description, params):
    return dict(op='register', space=G, id=group, name=name, description=description, params=[f'{group}.{p}' for p in params])


ops = [dict(op='space', space=G)]
# page: the frame of a space. Content goes into <id>.body
pg = 'page'
ops += [gx(pg, dict(kind='group', x=56, y=26, w=788, layout='column', gap=14)),
        gx(f'{pg}.title', dict(kind='state', value='Gallery', shape='text', **{'in': pg})),
        gx(f'{pg}.subtitle', dict(kind='state', value='Whole sections that build from data: one use each.', shape='text', **{'in': pg})),
        gx(f'{pg}.back', within(pg, **text('←  Observatory', 0, 0, 12, ('ink3',), action=['go', 'origin']))),
        gx(f'{pg}.heading', within(pg, **text(ref(f'{pg}.title'), 0, 0, 24, weight=560))),
        gx(f'{pg}.lede', within(pg, **text(ref(f'{pg}.subtitle'), 0, 0, 13, ('ink2',)))),
        gx(f'{pg}.body', within(pg, kind='group', layout='column', gap=16)),
        reg(pg, 'page', 'The frame of a space: back link, title and subtitle, then a column 788 wide. Place it at x 56, y 26 in a new space and put everything else in <id>.body (use fields {"in": "<id>.body"}). Params: title, subtitle.', ['title', 'subtitle'])]

# kpis: a row of headline figures from a list
k = 'kpis'
kpi_row = ['row', ['label', 'text'], ['value', 'any'], ['note', 'text'], ['tone', 'text']]
it = lambda n: ['get', ['item'], n]
ops += [gx(k, within(f'{pg}.body', kind='group', layout='row', gap=16)),
        gx(f'{k}.items', dict(kind='state', shape=['list', kpi_row], **{'in': k},
                              value=['list', ['list', 'Revenue', '$84,200', 'Up 12% on last month', ['ink']], ['list', 'Customers', '1,204', '41 new this week', ['ink']], ['list', 'Churn', '2.1%', 'Lowest in six months', ['good']]])),
        gx(f'{k}.card', dict(kind='group', layout='column', pad=20, gap=6, grow=1, fill=['surface'], color=['line'], radius=12, width=1, each=ref(f'{k}.items'), **{'in': k})),
        gx(f'{k}.label', within(f'{k}.card', **text(it(0), 0, 0, 11.5, ('ink3',), weight=520))),
        gx(f'{k}.value', within(f'{k}.card', **text(it(1), 0, 0, 30, color=it(3), weight=520))),
        gx(f'{k}.note', within(f'{k}.card', **text(it(2), 0, 0, 12, ('ink2',)))),
        reg(k, 'kpis', 'A row of headline figures, one card each, sharing the width equally. Params: items, a list of [label, value, note, tone] where value is text such as "$84,200" and tone is a colour such as ["ink"], ["good"], ["coral"], ["warn"].', ['items'])]

# panel: a titled surface; put content into <id>.body
pn = 'panel'
ops += [gx('pair', within(f'{pg}.body', kind='group', layout='row', gap=16, align='start')),
        gx(pn, within('pair', kind='group', layout='column', pad=20, gap=14, grow=1, fill=['surface'], color=['line'], radius=12, width=1)),
        gx(f'{pn}.title', dict(kind='state', value='Panel', shape='text', **{'in': pn})),
        gx(f'{pn}.note', dict(kind='state', value='', shape='text', **{'in': pn})),
        gx(f'{pn}.head', within(pn, kind='group', layout='row', justify='between', align='center')),
        gx(f'{pn}.name', within(f'{pn}.head', **text(ref(f'{pn}.title'), 0, 0, 14, weight=560))),
        gx(f'{pn}.aside', within(f'{pn}.head', **text(ref(f'{pn}.note'), 0, 0, 12, ('ink3',)))),
        gx(f'{pn}.body', within(pn, kind='group', layout='column', gap=10)),
        reg(pn, 'panel', 'A titled card. Put its content in <id>.body. Give it fields {"in": ..., "grow": 1} to share a row. Params: title, note (small text at the right of the title).', ['title', 'note'])]

# table: columns and rows as data; click a header to sort, a row to select
t = 'table'
col_row = ['row', ['label', 'text'], ['field', 'number'], ['align', ['one', 'left', 'right', 'money']], ['grow', 'number']]
view = ['if', ['lt', ref(f'{t}.sortby'), 0], ref(f'{t}.rows'), ['sort', ref(f'{t}.rows'), 'r', ['get', ['var', 'r'], ref(f'{t}.sortby')]]]
ops += [gx(t, within(f'{pn}.body', kind='group', layout='column', gap=2)),
        gx(f'{t}.columns', dict(kind='state', shape=['list', col_row], **{'in': t},
                                value=['list', ['list', 'Name', 0, 'left', 3], ['list', 'Team', 1, 'left', 2], ['list', 'Salary', 2, 'money', 2]])),
        gx(f'{t}.rows', dict(kind='state', shape=['list', ['list', 'any']], **{'in': t},
                             value=['list', ['list', 'Ana Souza', 'Design', 92000], ['list', 'Ben Carter', 'Engineering', 128000], ['list', 'Chen Wei', 'Sales', 101000]])),
        gx(f'{t}.sortby', dict(kind='state', value=-1, shape='number', label='column index sorted by, -1 for the given order', **{'in': t})),
        gx(f'{t}.selected', dict(kind='state', value=-1, shape='number', label='selected row in the shown order, -1 for none', **{'in': t})),
        gx(f'{t}.view', dict(kind='state', value=view, label='the rows in the order shown', **{'in': t})),
        gx(f'{t}.picked', dict(kind='state', value=['if', ['ge', ref(f'{t}.selected'), 0], ['get', ref(f'{t}.view'), ref(f'{t}.selected')], ['list']], label='the selected row, or an empty list', **{'in': t})),
        gx(f'{t}.head', within(t, kind='group', layout='row', gap=12, pad=10)),
        gx(f'{t}.hcell', within(f'{t}.head', kind='group', layout='row', each=ref(f'{t}.columns'), grow=it(3), justify=['if', ['eq', it(2), 'left'], 'start', 'end'], action=['set', f'{t}.sortby', ['get', ['item'], 1]])),
        gx(f'{t}.htext', within(f'{t}.hcell', **text(it(0), 0, 0, 11.5, color=['if', ['eq', ref(f'{t}.sortby'), it(1)], ['ink'], ['ink3']], weight=560))),
        gx(f'{t}.row', within(t, kind='group', layout='row', gap=12, pad=10, radius=8, each=ref(f'{t}.view'),
                              fill=['if', ['eq', ref(f'{t}.selected'), ['index']], ['raised'], TRANSPARENT], action=['set', f'{t}.selected', ['if', ['eq', ref(f'{t}.selected'), ['index']], -1, ['index']]])),
        gx(f'{t}.cell', within(f'{t}.row', kind='group', layout='row', each=ref(f'{t}.columns'), grow=it(3), justify=['if', ['eq', it(2), 'left'], 'start', 'end'])),
        gx(f'{t}.ctext', within(f'{t}.cell', **text(['if', ['eq', it(2), 'money'], ['money', ['get', ['item', f'{t}.row'], it(1)]], ['get', ['item', f'{t}.row'], it(1)]], 0, 0, 13.5, color=['if', ['eq', ['index'], 0], ['ink'], ['ink2']], font=['if', ['eq', it(2), 'left'], 'sans', 'mono']))),
        reg(t, 'table', 'A sortable, selectable table from data. Click a header to sort by it, a row to select it; read <id>.picked for the selected row and <id>.view for the rows as shown. Params: columns, a list of [label, field index, align, grow] where align is "left", "right" or "money" (a number shown as $12,500, still sorting as a number); rows, a list of lists; sortby (-1 for the given order).', ['columns', 'rows', 'sortby'])]

# kanban: columns and cards as data; clicking a card moves it to the next column
kb = 'kanban'
card_row = ['row', ['title', 'text'], ['note', 'text'], ['column', 'number'], ['tag', 'text'], ['tone', 'text']]
items = ref(f'{kb}.items')
one = lambda n: ['get', ['get', items, ['item']], n]
ncol = ['len', ref(f'{kb}.columns')]
ops += [gx(kb, within('pair', kind='group', layout='row', gap=14, grow=1, align='start')),
        gx(f'{kb}.columns', dict(kind='state', shape=['list', 'text'], value=['list', 'To do', 'Doing', 'Done'], **{'in': kb})),
        gx(f'{kb}.items', dict(kind='state', shape=['list', card_row], **{'in': kb},
                               value=['list', ['list', 'Write the brief', 'Ana', 0, 'High', ['coral']], ['list', 'Design review', 'Ben', 1, 'Normal', ['blue']], ['list', 'Launch notes', 'Chen', 2, 'Low', ['good']]])),
        gx(f'{kb}.col', within(kb, kind='group', layout='column', gap=10, grow=1, each=ref(f'{kb}.columns'))),
        gx(f'{kb}.colhead', within(f'{kb}.col', kind='group', layout='row', gap=8, align='center', pad=4)),
        gx(f'{kb}.colname', within(f'{kb}.colhead', **text(['item'], 0, 0, 13.5, weight=560))),
        gx(f'{kb}.colcount', within(f'{kb}.colhead', **text(['len', ['filter', items, 'c', ['eq', ['get', ['var', 'c'], 2], ['index']]]], 0, 0, 12, ('ink3',), font='mono'))),
        gx(f'{kb}.card', within(f'{kb}.col', kind='group', layout='column', pad=14, gap=8, fill=['surface'], color=['line'], radius=10, width=1,
                                each=['filter', ['range', ['len', items]], 'k', ['eq', ['get', ['get', items, ['var', 'k']], 2], ['index', f'{kb}.col']]],
                                action=['set', f'{kb}.items', ['put', items, ['item'], ['list', one(0), one(1), ['mod', ['+', one(2), 1], ncol], one(3), one(4)]]])),
        gx(f'{kb}.top', within(f'{kb}.card', kind='group', layout='row', justify='between', align='center', gap=8)),
        gx(f'{kb}.title', within(f'{kb}.top', **text(one(0), 0, 0, 13.5, weight=560))),
        gx(f'{kb}.tag', within(f'{kb}.top', kind='group', layout='row', pad=4, radius=7, fill=['cat', one(4), '24'])),
        gx(f'{kb}.tagt', within(f'{kb}.tag', **text(one(3), 0, 0, 10.5, color=one(4), weight=520))),
        gx(f'{kb}.note', within(f'{kb}.card', **text(one(1), 0, 0, 12, ('ink3',)))),
        reg(kb, 'kanban', 'A board: one column per name, cards placed by their column index, a count per column; clicking a card moves it to the next column. Read <id>.items for the cards as they are now. Params: columns, a list of names; items, a list of [title, note, column index, tag, tone] where tone is a colour such as ["coral"].', ['columns', 'items'])]
ops.append(dict(op='create', space='kit', id='gallery_door', node=text('Gallery  ↗', 760, 30, 12, ('ink3',), align='right', action=['go', G], label='whole sections from data')))
batches.append(ops)

# ---- a light space: the same parts, the theme overridden for this one space ----
L = 'light'
ops = [dict(op='space', space=L)] + [create(L, f'theme.{k}', dict(kind='state', value=v, label=f'this space\'s {k}')) for k, v in LIGHT.items()]
ops.append(dict(op='register', space=L, name='light_space', description='A new, empty light-coloured space: `use` it to create a space whose theme colours are light. Everything placed in it (page, panels, tables) follows. Arguments: none; give the new space name.'))
ops += [dict(op='use', space=L, name='page', id='p', x=56, y=26, args=dict(title='A light space', subtitle='The same parts and the same layout, with this space\'s own theme.')),
        dict(op='use', space=L, name='kpis', id='k', fields={'in': 'p.body'}, args=dict(items=['list', ['list', 'Readers', '12,480', 'This month', ['ink']], ['list', 'Growth', '+18%', 'On last month', ['good']], ['list', 'Bounce', '31%', 'Down 4 points', ['blue']]]))]
batches.append(ops)

# ---- Capital: a small operating model, laid out by the engine ----
P = 'plan'
net = ['-', ref('rev.value'), ['+', ref('cost.value'), ['*', 6000, ref('hires.value')]]]
cash = lambda m: ['+', ref('reserve.value'), ['*', ref('net'), m]]
losing = ['lt', ref('net'), 0]
ops = page(P, 'Capital', 'A monthly operating model. Drag a slider, or click a number and type.', chip=dict(label=['if', losing, 'Burning cash', 'Profitable'], tone=['if', losing, ['coral'], ['good']]))
ops += [create(P, 'net', dict(kind='state', value=net, label='monthly surplus')),
        create(P, 'body', within('page', kind='group', layout='row', gap=16)),
        create(P, 'inputs', panel('body', gap=22)),
        create(P, 'inputs_t', within('inputs', **text('Assumptions', 0, 0, 11.5, ('ink3',), weight=520))),
        slider(P, 'rev', 0, 0, 'Revenue / month', 80000, 0, 200000, 1000, **{'in': 'inputs'}),
        slider(P, 'cost', 0, 0, 'Operating costs / month', 38000, 0, 200000, 1000, **{'in': 'inputs'}),
        slider(P, 'hires', 0, 0, 'New hires · $6,000 each', 2, 0, 20, 1, **{'in': 'inputs'}),
        slider(P, 'reserve', 0, 0, 'Cash reserve', 120000, 0, 1000000, 5000, **{'in': 'inputs'}),
        create(P, 'right', within('body', kind='group', layout='column', gap=16, grow=1)),
        create(P, 'figures', within('right', kind='group', layout='row', gap=16)),
        create(P, 'c_net', panel('figures', grow=1)),
        dict(op='use', space=P, name='stat', id='surplus', x=0, y=0, fields={'in': 'c_net'}, args=dict(label='Monthly surplus', value=['money', ref('net')], tone=['if', losing, ['coral'], ['ink']], note=['if', losing, 'Spending more than it earns', 'After costs and new hires'])),
        create(P, 'c_run', panel('figures', grow=1)),
        dict(op='use', space=P, name='stat', id='runway', x=0, y=0, fields={'in': 'c_run'}, args=dict(label='Runway', value=['if', losing, ['cat', ['round', ['/', ref('reserve.value'), ['-', ref('net')]], 1], ' months'], 'No limit'], note=['if', losing, 'Until the reserve is gone', 'The reserve is growing'])),
        create(P, 'c_cash', panel('right')),
        create(P, 'c_cash_t', within('c_cash', **text('Cash over the next 12 months', 0, 0, 11.5, ('ink3',), weight=520))),
        dict(op='use', space=P, name='chart', id='cash', x=0, y=0, fields={'in': 'c_cash'},
             args=dict(values=['map', ['range', 0, 13], 'm', ['max', 0, cash(['var', 'm'])]], labels=['list', 'Now', 'Month 3', 'Month 6', 'Month 9', 'Month 12'], w=440, h=118, tone=['if', ['lt', cash(12), cash(0)], ['coral'], ['good']])),
        dict(op='register', space=P, name='operating_model', description='Revenue, costs, hires and reserve sliders with monthly surplus, runway and a 12-month cash chart.')]
batches.append(ops)

# ---- Orbit: a curve you can reshape, and set in motion ----
O = 'orbit'
t = ['/', ['*', 2, ['pi'], var('i')], 240]
phase = ['+', ref('ph.value'), ['*', ref('spin.value'), ['time']]]
ops = page(O, 'Orbit', 'x = sin(a·t + φ),  y = sin(b·t). One path with 241 computed points.')
ops += [create(O, 'body', within('page', kind='group', layout='row', gap=16)),
        create(O, 'inputs', panel('body', gap=22)),
        create(O, 'inputs_t', within('inputs', **text('Parameters', 0, 0, 11.5, ('ink3',), weight=520))),
        slider(O, 'a', 0, 0, 'a', 3, 1, 9, 1, **{'in': 'inputs'}),
        slider(O, 'b', 0, 0, 'b', 2, 1, 9, 1, **{'in': 'inputs'}),
        slider(O, 'ph', 0, 0, 'φ · phase', 0.55, 0, 6.28, 0.01, **{'in': 'inputs'}),
        slider(O, 'spin', 0, 0, 'Spin · radians per second', 0, 0, 2, 0.05, **{'in': 'inputs'}),
        create(O, 'stage', panel('body', grow=1)),
        create(O, 'ratio', within('stage', **text(['cat', ref('a.value'), ' : ', ref('b.value')], 0, 0, 11.5, ('ink3',), weight=520, font='mono'))),
        create(O, 'plot', within('stage', kind='group', w=460, h=300)),
        create(O, 'curve', within('plot', kind='path', x=230, y=150, color=['accent'], width=2,
                                  points=['map', ['range', 0, 241], 'i', ['list', ['*', 210, ['sin', ['+', ['*', ref('a.value'), t], phase]]], ['*', 140, ['sin', ['*', ref('b.value'), t]]]]]))]
batches.append(ops)

# ---- Studio: a tool with real state, one row template over a list ----
S = 'studio'
status = ['get', ['item'], 1]
tone3 = lambda v: ['get', ['list', '#8f8f8f', ['warn'], ['good']], v]
count = lambda v: ['len', ['filter', ref('tasks'), 't', ['eq', ['get', var('t'), 1], v]]]
ops = page(S, 'Studio', 'A checklist that keeps its state. Click a checkpoint to move it on.')
ops += [create(S, 'tasks', dict(kind='state', label='each task is [name, status]; status 0 to do, 1 doing, 2 done',
                                value=['list'] + [['list', n, 0] for n in ['Define the question', 'Gather evidence', 'Build the model', 'Review with a sceptic', 'Decide']])),
        create(S, 'done', dict(kind='state', value=count(2))),
        create(S, 'body', within('page', kind='group', layout='row', gap=16, align='start')),
        create(S, 'list', panel('body', grow=3, gap=4, pad=10)),
        create(S, 'list_t', within('list', kind='group', layout='row', pad=10)),
        create(S, 'list_tt', within('list_t', **text('Checkpoints', 0, 0, 11.5, ('ink3',), weight=520))),
        create(S, 'row', within('list', kind='group', layout='row', gap=12, pad=10, radius=8, align='center', each=ref('tasks'), fill='#00000000',
                                action=['set', 'tasks', ['put', ref('tasks'), ['index'], ['list', ['get', ['item'], 0], ['mod', ['+', status, 1], 3]]]], label='click to move on')),
        create(S, 'dot', within('row', kind='ellipse', w=14, h=14, width=1.5, color=tone3(status), fill=['if', ['eq', status, 2], ['good'], '#00000000'])),
        create(S, 'name', within('row', **text(['get', ['item'], 0], 0, 0, 14.5, color=['if', ['eq', status, 2], ['ink3'], ['ink']]), grow=1)),
        dict(op='use', space=S, name='chip', id='tag', x=0, y=0, fields={'in': 'row'}, args=dict(label=['get', ['list', 'To do', 'Doing', 'Done'], status], tone=tone3(status))),
        create(S, 'side', within('body', kind='group', layout='column', gap=16, grow=2)),
        create(S, 'c_done', panel('side')),
        dict(op='use', space=S, name='stat', id='progress', x=0, y=0, fields={'in': 'c_done'}, args=dict(label='Progress', value=['cat', ref('done'), ' of ', ['len', ref('tasks')], ' done'], tone=['if', ['eq', ref('done'), ['len', ref('tasks')]], ['good'], ['ink']], note=['cat', count(1), ' in progress · ', count(0), ' to do'])),
        create(S, 'bar', within('c_done', kind='group', h=4)),
        create(S, 'bar_back', within('bar', kind='rect', x=0, y=0, w=250, h=4, radius=2, color=['track'])),
        create(S, 'bar_fill', within('bar', kind='rect', x=0, y=0, w=['*', 250, ['/', ref('done'), ['max', 1, ['len', ref('tasks')]]]], h=4, radius=2, color=['good'])),
        create(S, 'reset', within('side', **text('Reset all', 0, 0, 12, ('ink3',), action=['set', 'tasks', ['map', ref('tasks'), 't', ['list', ['get', var('t'), 0], 0]]])))]
batches.append(ops)

# ---- Observatory: the place you arrive ----
H = 'origin'
# The figure: you and your agents as two circles of dots, and what you share where they overlap.
# Drag it sideways to pull the circles together or apart.
STEP, COLS, ROWS, R = 7, 31, 19, 62
px = ['*', STEP, ['mod', var('k'), COLS]]
py = ['*', STEP, ['floor', ['/', var('k'), COLS]]]
d2 = lambda cx: ['+', ['pow', ['-', px, cx], 2], ['pow', ['-', py, R], 2]]
in_you = ['le', d2(R), R * R]
bx = ['+', R, ref('gap')]
in_agents = ['le', d2(bx), R * R]
on_ring = ['and', in_agents, ['gt', d2(bx), (R - 9) ** 2]]
figure = lambda cond: ['map', ['filter', ['range', COLS * ROWS], 'k', cond], 'k', ['list', px, py]]
FX, FY = 349, 122
ops = [create(H, 'title', text('Observatory', 56, 40, 22, weight=560)),
       create(H, 'lede', text('Your agents work here, where you can see them.', 56, 74, 13.5, ('ink2',))),
       create(H, 'lede2', text('Glance to follow. Step inside to check. Change anything they change.', 56, 94, 13.5, ('ink3',))),
       create(H, 'workshop_door', text('Workshop  ↗', 844, 44, 12, ('ink3',), align='right', action=['go', W], label='where parts and the theme live')),
       create(H, 'gap', dict(kind='state', value=78, label='distance between the two circles')),
       create(H, 'you', dict(kind='dots', x=FX, y=FY, size=4.2, color=['ink2'], points=figure(['and', in_you, ['not', in_agents]]), label='you')),
       create(H, 'agents', dict(kind='dots', x=FX, y=FY, size=4.2, color=['ink2'], points=figure(['and', on_ring, ['not', in_you]]), label='your agents')),
       create(H, 'shared', dict(kind='dots', x=FX, y=FY, size=4.2, color=['good'], points=figure(['and', in_you, in_agents]), label='what you share')),
       create(H, 'you_t', text('you', FX + R, FY + 134, 11, ('ink3',), align='center')),
       create(H, 'agents_t', text('your agents', ['+', FX + R, ref('gap')], FY + 134, 11, ('ink3',), align='center')),
       create(H, 'reach', dict(kind='rect', x=FX, y=FY, w=COLS * STEP, h=ROWS * STEP, color='#00000000', label='drag sideways',
                               drag=['set', 'gap', ['clamp', ['round', ['-', ['pointer', 'x'], R]], 28, 2 * R + 14]])),
       create(H, 'hub', dict(kind='ellipse', x=448, y=FY + 152, w=4, h=4, color=['track']))]
for k, (space, name, desc, kind, col) in enumerate([('plan', 'Capital', 'An operating model you can push around', 'model', 'good'),
                                                     ('orbit', 'Orbit', 'A curve you can reshape and set in motion', 'motion', 'accent'),
                                                     ('studio', 'Studio', 'A checklist that keeps its state', 'tool', 'warn')]):
    x = 56 + k * 268
    ops += [create(H, f'{space}_card', dict(kind='rect', x=x, y=290, w=252, h=206, radius=12, fill=['surface'], color=['line'], width=1)),
            create(H, f'{space}_door', dict(kind='portal', space=space, x=x + 10, y=300, w=232, h=139, radius=6)),
            create(H, f'{space}_name', text(name, x + 14, 452, 14, weight=560, action=['go', space])),
            create(H, f'{space}_kind', text(kind, x + 238, 454, 11, (col,), align='right', weight=520)),
            create(H, f'{space}_desc', text(desc, x + 14, 473, 11.5, ('ink3',))),
            create(H, f'{space}_tie', dict(kind='link', **{'from': 'hub', 'to': f'{space}_card'}, color=['line'], width=1))]
ops += [create(H, 'invite', text('Start claude or codex in this folder and say what you want to see here.', 56, 514, 12, ('ink3',)))]
batches.append(ops)

with tempfile.TemporaryDirectory() as tmp:
    env = dict(os.environ, MEDIUM_DB=str(Path(tmp) / 'w.db'))
    env.pop('MEDIUM_SEED', None)
    for n, ops in enumerate(batches):
        p = subprocess.run([BIN, 'apply'], input=json.dumps(dict(base=n, author='engine', ops=ops)), capture_output=True, text=True, env=env)
        if p.returncode:
            sys.exit(f'batch {n} was refused: {p.stderr}')
        if 'faults' in p.stdout:
            sys.exit(f'batch {n} left faults: {p.stdout}')
    world = subprocess.run([BIN, 'world'], capture_output=True, text=True, env=env, check=True).stdout
    # The guided home and offline company are authored in the live world.
    # Keep both when regenerating the underlying library and older examples.
    current = json.loads((ROOT / 'worlds/initial.json').read_text())
    if 'guide_step' in current['spaces']['origin']:
        rebuilt = json.loads(world)
        for space in ('origin', 'northstar'):
            rebuilt['spaces'][space] = current['spaces'][space]
        world = json.dumps(rebuilt, ensure_ascii=False, separators=(',', ':')) + '\n'
        seed = Path(tmp) / 'starter.json'
        seed.write_text(world)
        env.update(MEDIUM_DB=str(Path(tmp) / 'preview.db'), MEDIUM_SEED=str(seed))
    for space in json.loads(world)['spaces']:
        subprocess.run([BIN, 'see', space, '--width', '1200', '--out', str(ROOT / f'worlds/preview/{space}.png')], env=env, check=True, capture_output=True)
(ROOT / 'worlds/initial.json').write_text(world)
w = json.loads(world)
print(f"worlds/initial.json: {len(world)} bytes, spaces " + ', '.join(f"{k} ({len(v)})" for k, v in w['spaces'].items()) + f"; {len(w['library'])} capabilities")
