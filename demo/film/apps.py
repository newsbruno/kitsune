"""The scripted applications: for each, the request a person types, the plan the planner answers with, and the
program each builder answers with."""
import json, sys
from pathlib import Path

def at(i, f='value'): return ['@', i, f]
def var(n): return ['var', n]
def lst(*a): return ['list', *a]
def T(id_, inn, text, **k): return {'op': 'create', 'id': id_, 'node': {'kind': 'text', 'in': inn, 'text': text, **k}}
def G(id_, inn, **k): return {'op': 'create', 'id': id_, 'node': {'kind': 'group', 'in': inn, **k}}
def N(id_, inn, kind, **k): return {'op': 'create', 'id': id_, 'node': {'kind': kind, 'in': inn, **k}}
def U(id_, inn, name, args, **f): return {'op': 'use', 'name': name, 'id': id_, 'fields': {'in': inn, **f}, 'args': args}
def region(id_, title, role, brief, parent='root', **k):
    r = dict(id=id_, parent=parent, screen='all', role=role, strip=False, title=title, layout='column', cols=0, grow=0, fixed=0, scroll=False, newest_last=False, reads=[], writes=[], brief=brief)
    r.update(k); return r

def crm(L):
    s = L['crm']
    stages = s['stages']
    deals = [[n, c, v, stages[g], o] for n, c, v, g, o in s['deals']]
    rows = at('deals')
    val = lambda r: ['get', var(r), 'deals.value']
    stage = lambda r: ['get', var(r), 'deals.stage']
    total = lambda cond: ['sum', ['map', ['filter', rows, 'r', cond], 'r', val('r')]]
    is_won = ['eq', stage('r'), stages[3]]
    open_sum, won_sum = total(['not', is_won]), total(is_won)
    n_open = ['len', ['filter', rows, 'r', ['not', is_won]]]
    n_won = ['len', ['filter', rows, 'r', is_won]]
    plan = dict(space='crm', title=s['title'], kind_word='CRM', summary=s['summary'], root_layout='row', tall=0,
        needs=[dict(need=n, region=r) for n, r in s['needs']],
        screens=[dict(id='main', title=s['title'])], workers=[],
        data=[dict(id='deals', shape=['list', ['row', ['name', 'text'], ['company', 'text'], ['value', 'number'], ['stage', 'text'], ['owner', 'text']]], sample=deals, about=s['about'], shared='')],
        regions=[
            region('side', s['nav_title'], 'sidebar', s['b_side'], fixed=178, reads=['deals']),
            region('body', '', 'container', '', grow=1),
            region('top', s['title'], 'header', s['b_top'], parent='body', strip=True, fixed=48, layout='row', reads=['deals'], writes=['deals']),
            region('kpis', s['kpi_title'], 'totals', s['b_kpis'], parent='body', fixed=146, reads=['deals']),
            region('work', '', 'container', '', parent='body', grow=1, layout='row'),
            region('deals', s['deals_title'], 'deal table', s['b_deals'], parent='work', grow=3, scroll=True, reads=['deals']),
            region('stages', s['stage_title'], 'breakdown', s['b_stages'], parent='work', grow=2, reads=['deals']),
        ])
    # --- sidebar
    side = [G('side_col', 'r_side', layout='column', gap=4, grow=1),
            G('side_brand', 'side_col', layout='row', gap=10, align='center', pad=4),
            G('side_mark', 'side_brand', layout='row', pad=7, radius=9, fill=['tint', ['accent'], 0.16]),
            N('side_mark_i', 'side_mark', 'icon', name='briefcase', size=16, color=['accent']),
            T('side_name', 'side_brand', s['brand'], size=17, font='serif', color=['ink']),
            T('side_cap', 'side_col', s['workspace'], size=10, spacing=1, color=['ink3'])]
    for i, (icon, label) in enumerate(zip(['chart-column', 'user', 'circle-check', 'file-text'], s['nav'])):
        g = f'side_n{i}'
        side += [G(g, 'side_col', layout='row', gap=10, align='center', pad=8, radius=8, fill=['tint', ['ink'], 0.08] if i == 0 else ['tint', ['ink'], ['if', ['hover'], 0.05, 0]]),
                 N(g + '_i', g, 'icon', name=icon, size=15, color=['ink'] if i == 0 else ['ink2']),
                 T(g + '_t', g, label, size=13, weight=600 if i == 0 else 450, color=['ink'] if i == 0 else ['ink2'])]
    side += [G('side_gap', 'side_col', grow=1),
             T('side_goal_cap', 'side_col', s['goal'], size=10, spacing=1, color=['ink3']),
             T('side_goal_v', 'side_col', ['money', won_sum], size=22, font='serif', color=['ink']),
             T('side_goal_n', 'side_col', s['goal_note'], size=12, color=['ink2']),
             U('side_meter', 'side_col', 'meter', {'value': ['min', 1, ['/', won_sum, 150000]], 'w': 146, 'tone': ['good']})]
    # --- header
    new = lst(s['new_name'], s['new_company'], 18000, stages[0], s['new_owner'])
    top = [N('top_q', 'r_top', 'state', value='', shape='text'),
           T('top_title', 'r_top', s['title'], size=22, font='serif', color=['ink']),
           T('top_count', 'r_top', ['cat', ['len', rows], ' ', s['deals_word']], size=12, color=['ink3']),
           G('top_gap', 'r_top', grow=1),
           G('top_search', 'r_top', layout='row', gap=8, align='center', pad=8, radius=8, fill=['raised'], w=190),
           N('top_search_i', 'top_search', 'icon', name='search', size=14, color=['ink3']),
           T('top_search_t', 'top_search', ['if', ['eq', at('top_q'), ''], s['search'], at('top_q')], size=13, color=['if', ['eq', at('top_q'), ''], ['ink3'], ['ink']], edit='top_q', grow=1),
           G('top_new', 'r_top', layout='row', gap=6, align='center', pad=8, radius=8, fill=['if', ['hover'], ['ink2'], ['ink']], action=['set', 'deals', ['append', rows, new]]),
           N('top_new_i', 'top_new', 'icon', name='plus', size=14, color=['surface']),
           T('top_new_t', 'top_new', s['new'], size=13, weight=600, color=['surface'])]
    # --- totals
    kpis = [U('kpis_k', 'r_kpis', 'kpis', {'items': lst(
        lst(s['k_open'], ['money', open_sum], ['cat', n_open, ' ', s['deals_word']], ['ink']),
        lst(s['k_won'], ['money', won_sum], ['cat', n_won, ' ', s['deals_word']], ['good']),
        lst(s['k_rate'], ['cat', ['round', ['*', 100, ['/', n_won, ['max', 1, ['len', rows]]]]], '%'], s['k_rate_n'], ['blue']),
        lst(s['k_avg'], ['money', ['round', ['/', ['+', open_sum, won_sum], ['max', 1, ['len', rows]]]]], s['k_avg_n'], ['ink']))})]
    # --- table
    shown = ['filter', rows, 'r', ['or', ['contains', ['get', var('r'), 'deals.name'], at('top_q')], ['contains', ['get', var('r'), 'deals.company'], at('top_q')]]]
    table = [U('deals_t', 'r_deals', 'table', {'columns': lst(lst(s['c_deal'], 0, 'left', 4), lst(s['c_company'], 1, 'left', 3), lst(s['c_stage'], 3, 'left', 3), lst(s['c_owner'], 4, 'left', 2), lst(s['c_value'], 2, 'money', 2)), 'rows': shown, 'sortby': -1})]
    # --- by stage
    of = lambda: ['sum', ['map', ['filter', rows, 'r', ['eq', stage('r'), ['item']]], 'r', val('r')]]
    tones = lst(['ink3'], ['blue'], ['warn'], ['good'])
    st = [T('stages_cap', 'r_stages', s['stage_title'], size=15, weight=600, color=['ink']),
          T('stages_sub', 'r_stages', s['stage_sub'], size=12, color=['ink3']),
          G('stages_list', 'r_stages', layout='column', gap=12, each=lst(*stages)),
          G('stages_row', 'stages_list', layout='column', gap=5),
          G('stages_head', 'stages_row', layout='row', align='center', gap=8),
          N('stages_dot', 'stages_head', 'ellipse', w=8, h=8, color=['get', tones, ['index']]),
          T('stages_name', 'stages_head', ['item'], size=13, color=['ink'], grow=1),
          T('stages_val', 'stages_head', ['money', of()], size=13, font='mono', color=['ink2']),
          G('stages_track', 'stages_row', h=6, radius=3, fill=['raised']),
          N('stages_fill', 'stages_track', 'rect', x=0, y=0, h=6, radius=3, w=['max', 6, ['*', 230, ['/', of(), ['max', 1, ['+', open_sum, won_sum]]]]], color=['get', tones, ['index']]),
          G('stages_gap', 'r_stages', h=6),
          T('stages_next', 'r_stages', s['next_title'], size=15, weight=600, color=['ink']),
          G('stages_todo', 'r_stages', layout='column', gap=8, each=lst(*[lst(a, b) for a, b in s['next']])),
          G('stages_item', 'stages_todo', layout='row', gap=8, align='center'),
          N('stages_item_i', 'stages_item', 'icon', name='circle-check', size=14, color=['ink3']),
          T('stages_item_t', 'stages_item', ['get', ['item'], 0], size=13, color=['ink'], grow=1),
          T('stages_item_w', 'stages_item', ['get', ['item'], 1], size=12, color=['ink3'])]
    return dict(request=s['request'], plan=plan, plan_seconds=3.2,
                regions={'r_side': side, 'r_top': top, 'r_kpis': kpis, 'r_deals': table, 'r_stages': st},
                seconds={'r_side': 2.4, 'r_top': 1.8, 'r_kpis': 2.8, 'r_deals': 3.6, 'r_stages': 4.2})

def projects(L):
    s = L['projects']
    rows = at('projects')
    f = lambda r, k: ['get', var(r), 'projects.' + k]
    hours = ['sum', ['map', rows, 'r', f('r', 'hours')]]
    budget = ['sum', ['map', rows, 'r', f('r', 'budget')]]
    active = ['len', ['filter', rows, 'r', ['ne', f('r', 'status'), 2]]]
    over = ['len', ['filter', rows, 'r', ['gt', f('r', 'hours'), f('r', 'budget')]]]
    plan = dict(space='projects', title=s['title'], kind_word='Tracker', summary=s['summary'], root_layout='column', tall=0,
        needs=[dict(need=n, region=r) for n, r in s['needs']], screens=[dict(id='main', title=s['title'])], workers=[],
        data=[dict(id='projects', shape=['list', ['row', ['name', 'text'], ['client', 'text'], ['status', 'number'], ['hours', 'number'], ['budget', 'number'], ['due', 'text']]], sample=[list(r) for r in s['rows']], about=s['about'], shared='')],
        regions=[
            region('top', s['title'], 'header', s['b_top'], strip=True, fixed=48, layout='row', reads=['projects'], writes=['projects']),
            region('kpis', s['kpi_title'], 'totals', s['b_kpis'], fixed=132, reads=['projects']),
            region('work', '', 'container', '', grow=1, layout='row'),
            region('board', s['board_title'], 'board', s['b_board'], parent='work', grow=3, scroll=True, reads=['projects']),
            region('hours', s['hours_title'], 'budget list', s['b_hours'], parent='work', grow=2, scroll=True, reads=['projects']),
        ])
    top = [G('top_mark', 'r_top', layout='row', pad=7, radius=9, fill=['tint', ['blue'], 0.16]),
           N('top_mark_i', 'top_mark', 'icon', name='folder', size=16, color=['blue']),
           T('top_title', 'r_top', s['title'], size=22, font='serif', color=['ink']),
           T('top_count', 'r_top', ['cat', active, ' ', s['active_word']], size=12, color=['ink3']),
           G('top_gap', 'r_top', grow=1),
           G('top_new', 'r_top', layout='row', gap=6, align='center', pad=8, radius=8, fill=['if', ['hover'], ['ink2'], ['ink']], action=['set', 'projects', ['append', rows, lst(*s['new'])]]),
           N('top_new_i', 'top_new', 'icon', name='plus', size=14, color=['surface']),
           T('top_new_t', 'top_new', s['add'], size=13, weight=600, color=['surface'])]
    kpis = [U('kpis_k', 'r_kpis', 'kpis', {'items': lst(
        lst(s['k_active'], active, s['k_active_n'], ['ink']),
        lst(s['k_hours'], ['cat', ['fmt', hours], ' h'], ['cat', s['k_of'], ' ', ['fmt', budget], ' h'], ['blue']),
        lst(s['k_used'], ['cat', ['round', ['*', 100, ['/', hours, ['max', 1, budget]]]], '%'], s['k_used_n'], ['good']),
        lst(s['k_over'], over, s['k_over_n'], ['coral']))})]
    tone = ['if', ['gt', f('r', 'hours'), f('r', 'budget')], ['coral'], ['if', ['eq', f('r', 'status'), 2], ['good'], ['blue']]]
    mine = ['filter', rows, 'r', ['eq', f('r', 'status'), ['index', 'board_col']]]
    g = lambda k: ['get', ['item'], 'projects.' + k]
    dot = ['if', ['gt', g('hours'), g('budget')], ['coral'], ['if', ['eq', g('status'), 2], ['good'], ['blue']]]
    board = [G('board_cols', 'r_board', layout='row', gap=12, align='start', grow=1),
             G('board_col', 'board_cols', layout='column', gap=8, grow=1, each=lst(*s['columns'])),
             G('board_head', 'board_col', layout='row', gap=6, align='center'),
             T('board_name', 'board_head', ['upper', ['item']], size=10, spacing=1, color=['ink3'], grow=1),
             T('board_n', 'board_head', ['len', mine], size=11, font='mono', color=['ink3']),
             G('board_cards', 'board_col', layout='column', gap=8, each=mine),
             G('board_card', 'board_cards', layout='column', gap=4, pad=10, radius=8, fill=['if', ['hover'], ['raised'], ['surface']], color=['line'], width=1),
             T('board_t', 'board_card', g('name'), size=13, weight=600, color=['ink']),
             T('board_c', 'board_card', g('client'), size=12, color=['ink2']),
             G('board_foot', 'board_card', layout='row', gap=6, align='center'),
             N('board_dot', 'board_foot', 'ellipse', w=7, h=7, color=dot),
             T('board_due', 'board_foot', g('due'), size=11, color=['ink3'])]
    share = ['/', ['get', ['item'], 'projects.hours'], ['max', 1, ['get', ['item'], 'projects.budget']]]
    late = ['gt', ['get', ['item'], 'projects.hours'], ['get', ['item'], 'projects.budget']]
    hrs = [T('hours_cap', 'r_hours', s['hours_title'], size=15, weight=600, color=['ink']),
           T('hours_sub', 'r_hours', s['hours_sub'], size=12, color=['ink3']),
           G('hours_list', 'r_hours', layout='column', gap=11, each=rows),
           G('hours_row', 'hours_list', layout='column', gap=5),
           G('hours_head', 'hours_row', layout='row', align='center', gap=8),
           T('hours_name', 'hours_head', ['get', ['item'], 'projects.name'], size=13, color=['ink'], grow=1),
           T('hours_val', 'hours_head', ['cat', ['get', ['item'], 'projects.hours'], ' / ', ['get', ['item'], 'projects.budget'], ' h'], size=12, font='mono', color=['if', late, ['coral'], ['ink2']]),
           G('hours_track', 'hours_row', h=6, radius=3, fill=['raised']),
           N('hours_fill', 'hours_track', 'rect', x=0, y=0, h=6, radius=3, w=['max', 6, ['*', 230, ['min', 1, share]]], color=['if', late, ['coral'], ['blue']])]
    return dict(request=s['request'], plan=plan, plan_seconds=2.8,
                regions={'r_top': top, 'r_kpis': kpis, 'r_board': board, 'r_hours': hrs},
                seconds={'r_top': 1.8, 'r_kpis': 2.6, 'r_board': 3.8, 'r_hours': 3.2})

EN = {'crm': dict(
    request='Build a sales CRM for my studio: a pipeline of deals with company, stage, owner and value, totals at the top, a breakdown by stage, a search, and a button to add a deal.',
    title='Pipeline', summary='deals by stage', about='the sales pipeline', brand='Northstar', workspace='WORKSPACE', nav_title='Navigation',
    nav=['Pipeline', 'Contacts', 'Tasks', 'Reports'], goal='WON THIS QUARTER', goal_note='of a $150,000 goal',
    stages=['Lead', 'Proposal', 'Negotiation', 'Won'],
    deals=[('Website redesign', 'Harbor Coffee', 24000, 1, 'Ana'), ('Brand refresh', 'Cedar Labs', 18500, 2, 'Bruno'), ('Annual retainer', 'Olive Studio', 42000, 3, 'Ana'), ('Packaging system', 'Juniper Foods', 12800, 0, 'Morgan'),
           ('Mobile app', 'Fieldwork', 56000, 2, 'Bruno'), ('Launch campaign', 'Alto Labs', 31000, 3, 'Morgan'), ('Design audit', 'Evergreen', 7400, 0, 'Ana'), ('E-commerce build', 'Oak Works', 38000, 1, 'Bruno')],
    needs=[('each deal shows company, stage, owner and value', 'deals'), ('totals at the top', 'kpis'), ('a breakdown by stage', 'stages'), ('deals can be searched', 'top'), ('a button adds a deal', 'top')],
    b_side='Brand, navigation and the amount won against the quarter goal.', b_top='Title, deal count, a search that filters the table, and a New deal button that appends a deal.',
    b_kpis='Open pipeline, won, win rate and average deal, computed from deals.', b_deals='A sortable table of deals filtered by the search.', b_stages='Value per stage with a bar for its share.',
    kpi_title='Totals', deals_title='Deals', stage_title='By stage', stage_sub='Share of total value', deals_word='deals', search='Search deals', new='New deal',
    new_name='Spring catalogue', new_company='Northwind Press', new_owner='Ana',
    next_title='Next steps', next=[('Send proposal', 'Fieldwork'), ('Book kickoff call', 'Olive Studio'), ('Follow up on quote', 'Oak Works')],
    k_open='Open pipeline', k_won='Won', k_rate='Win rate', k_rate_n='of all deals', k_avg='Average deal', k_avg_n='across the pipeline',
    c_deal='Deal', c_company='Company', c_stage='Stage', c_owner='Owner', c_value='Value')}
EN['projects'] = dict(
    request='Build a project tracker: a board of projects by status, the hours logged against each budget, totals at the top, and a button to add a project.',
    title='Projects', summary='projects by status', about='studio projects', kpi_title='Totals', board_title='Board', hours_title='Hours against budget', hours_sub='Logged of agreed hours',
    columns=['Planned', 'In progress', 'Done'], active_word='active', add='Add project', new=('Spring catalogue', 'Northwind Press', 0, 0, 60, 'Due 2 Mar'),
    rows=[('Website redesign', 'Harbor Coffee', 1, 36, 40, 'Due 14 Feb'), ('Brand refresh', 'Cedar Labs', 1, 52, 48, 'Due 21 Feb'), ('Annual report', 'Olive Studio', 0, 0, 30, 'Due 3 Mar'),
          ('Packaging system', 'Juniper Foods', 2, 64, 70, 'Delivered'), ('Mobile app', 'Fieldwork', 1, 88, 120, 'Due 28 Mar'), ('Launch campaign', 'Alto Labs', 0, 6, 45, 'Due 10 Mar'), ('Design audit', 'Evergreen', 2, 18, 20, 'Delivered')],
    needs=[('projects sit on a board by status', 'board'), ('hours logged show against each budget', 'hours'), ('totals at the top', 'kpis'), ('a button adds a project', 'top')],
    b_top='Title, how many projects are active, and an Add project button that appends one.', b_kpis='Active projects, hours logged, share of budget used and how many are over budget.',
    b_board='A board with a column per status and a card per project.', b_hours='Each project with its hours against its budget and a bar, coral when over.',
    k_active='Active projects', k_active_n='planned or in progress', k_hours='Hours logged', k_of='of', k_used='Budget used', k_used_n='across all projects', k_over='Over budget', k_over_n='need a conversation')
APPS = {'crm': crm, 'projects': projects}
if __name__ == '__main__':
    out = Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
    for name, make in APPS.items():
        (out / f'{name}.json').write_text(json.dumps(make(EN), ensure_ascii=False))
    print(sorted(p.name for p in out.iterdir()))
