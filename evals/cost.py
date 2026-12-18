"""Cost test: the same application, built by the same agent, in the engine and in ordinary stacks.

    python3 evals/cost.py LABEL [--brief crm] [--targets engine,html,react,python] [--timeout 1500]
    python3 evals/cost.py LABEL --report          # rewrite the table from the saved results

One Codex run per way of building, one after another (never two at once), each in its own fresh folder.
For each it records: seconds, tokens (fresh input, cached input, output), what those tokens cost at the
prices below, and what the run used of this machine (peak memory and average processor of the whole
process tree, sampled every two seconds). Results and what was built are kept in
evals/results/cost/LABEL/, so a run can be checked and repeated.

Prices are the model's list price per million tokens and are arguments, because they change:
    --price-in 10 --price-cached 1 --price-out 50
A subscription does not bill per token; the dollar figure is what the same tokens cost through the API.

Nothing is downloaded. The React project is made from packages already in the npm cache
(npm install --offline); if they are not there that target is skipped and the table says so.
"""
import argparse
import json
import os
import shutil
import subprocess
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

BRIEFS = {
    'crm': "Build a CRM for a small agency. It has a contact list (name, company, email, stage, deal value, last contact date) with about ten realistic contacts and a search box that filters as I type. A pipeline shows the deals in four stages (Lead, Qualified, Proposal, Won) with the count and total value of each stage, and I can move a deal to the next stage. Clicking a contact shows its details and its notes, and I can add a note. A form adds a new contact, which appears in the list and the pipeline. Three headline numbers follow the data: open pipeline value, deals won this month, and contacts with no contact in the last 30 days. What I change is still there when I close and reopen it. It should look like a polished commercial product.",
    'agency': "Build the system my small agency runs on. Clients: a list with name, contact email and status (Active, Paused, Past); I can add a client and change its status. Projects: each belongs to a client and has a name, budget, deadline and status (Planned, Active, Done); I can add a project for a client, mark it done, and see a client's projects on the client. Tasks: each belongs to a project and has a title, an owner from a team of four people, a due date and a done box; I can add a task, tick it done, and filter tasks by owner. Time: I can log hours against a project with a date and a note, and each project shows hours logged and their cost at that person's hourly rate against its budget, with a warning when it is over budget. Invoices: I can create an invoice for a client from its unbilled hours, which marks those hours billed; an invoice is Draft, Sent or Paid and I can move it forward. A dashboard shows revenue invoiced this month, the unpaid invoices total, active projects, tasks due this week, and the three projects closest to their deadline. Overdue tasks and projects past their deadline are marked. A search finds clients, projects and tasks by name. Everything I change is kept and every number follows the data. Start with realistic data: five clients, eight projects, about twenty tasks, time entries and three invoices. It should look like a polished commercial product.",
    'invoices': "Build an invoices app for a small design studio. It shows three headline numbers (total outstanding, paid this month, number overdue), a list of about eight invoices (client, description, amount, due date, and a status of Draft, Sent, Paid or Overdue), and a control to filter the list by status. A form adds a new invoice (client, amount, due date) and it appears in the list. Clicking an invoice selects it and shows its details with a \"Mark as paid\" button, which changes its status in the list. The headline numbers always follow the data. Use realistic data. It should look like a polished commercial product.",
}

# Everyday company systems, each with the rules that make it real (a target by priority, a double booking
# refused, a second approval). Graded with evals/grade.py against evals/checklists/NAME.txt.
BRIEFS.update({
    'stock': "Build the inventory system our warehouse runs on. Products: name, SKU, supplier, quantity on hand, reorder point and unit cost; products at or below their reorder point are marked as low, and I can add a product. I can receive stock for a product (the quantity goes up) and issue stock (it goes down); issuing more than is on hand is refused and says why. Every receipt and issue is kept as a movement with product, amount, date and reason. Purchase orders: I create one for a supplier with a product and a quantity, and move it from Draft to Sent to Received; receiving it adds the quantity to stock, once only. Suppliers show their contact details and the products they supply. I can search products by name or SKU and show only the low ones. A dashboard shows total stock value, the number of low products, the number of open purchase orders and recent movements. Everything I change is kept and every number follows the data. Start with realistic data: twelve products, four suppliers, three purchase orders and recent movements. It should look like a polished commercial product.",
    'helpdesk': "Build the support desk our team answers customers with. Tickets: subject, customer, priority (Urgent, High, Normal, Low), status (Open, Waiting, Solved), and an assignee from four agents; I can create a ticket with a description, assign it, and change its status and priority. Opening a ticket shows its conversation in order with who wrote each message; I can add a public reply or an internal note, and notes look different. Each ticket has a response target set by its priority (Urgent 4 hours, High 8, Normal 24, Low 72); a ticket past its target is marked as breached, and a solved ticket no longer counts as breached. The ticket's customer is shown with their plan and their other tickets. I can filter the list by status and by assignee and search by subject or customer. A dashboard shows open, breached and unassigned tickets and how many open tickets each agent has. Everything I change is kept and every number follows the data. Start with realistic data: about fifteen tickets, eight customers and four agents. It should look like a polished commercial product.",
    'clinic': "Build the booking system for our physiotherapy clinic. A week view shows appointments placed by day and time; I can go to the next and the previous week and show only one practitioner. I book an appointment by choosing patient, practitioner, service, day and time; its length and price come from the service. Booking a practitioner over another of their appointments is refused and says why, while two practitioners can work at the same time. An appointment is Booked, Arrived, Completed, No-show or Cancelled and I can change that; cancelling frees the time, and I can move an appointment to another time. Patients: name, phone and last visit, with a search; I can add a patient, see their past and coming appointments, and add a note. A waiting list holds patients who want an earlier time, and I can book one from it. Today shows the day's appointments, who has arrived, and the income expected today. Everything I change is kept and every number follows the data. Start with realistic data: three practitioners, five services, twelve patients and about twenty appointments. It should look like a polished commercial product.",
    'expenses': "Build the expense approval system our company uses. An expense has an employee, category, amount, date and description, and belongs to the employee's department; I can submit one. It starts as Submitted and a manager approves or rejects it; rejecting needs a reason, which is kept and shown. An expense above $500 also needs finance to approve it before it counts as approved. An approved expense can be marked as reimbursed; one that is not approved cannot. Each category has a limit and an expense over it is flagged. Every decision is recorded on the expense with who, what and when. Each department has a monthly budget and shows what is spent and what is left, with a warning when it is over; only approved and reimbursed expenses count as spent. I can filter by status and by department and search by employee or description. A dashboard shows the amount waiting for approval, approved this month, waiting for reimbursement, and spending by category as a chart. Everything I change is kept and every number follows the data. Start with realistic data: eight employees, four departments, six categories and about twenty expenses. It should look like a polished commercial product.",
})

# what is added to the brief for each ordinary stack; the engine gets the brief alone
STACKS = {
    'html': "Deliver it as a single file, index.html, in this folder, with no dependencies and no network.",
    'react': "This folder is an empty Vite + React project with its packages already installed; write the app in src/ and make 'npm run build' pass. There is no network, so add no packages.",
    'python': "Deliver it as a Python web application in this folder using only the standard library (http.server and sqlite3, no packages): 'python3 app.py' serves it on http://127.0.0.1:8765 and keeps its data in a SQLite file here. There is no network.",
}


def tree(pid):
    """(resident memory in MB, processor % of one core) of a process and everything it started."""
    out = subprocess.run(['ps', '-axo', 'pid=,ppid=,rss=,%cpu='], capture_output=True, text=True).stdout
    rows = [line.split() for line in out.splitlines()]
    kids = {}
    for r in rows:
        if len(r) == 4:
            kids.setdefault(r[1], []).append(r)
    seen, todo, rss, cpu = set(), [str(pid)], 0.0, 0.0
    for r in rows:
        if len(r) == 4 and r[0] == str(pid):
            rss, cpu = float(r[2]), float(r[3])
    while todo:
        p = todo.pop()
        for r in kids.get(p, []):
            if r[0] not in seen:
                seen.add(r[0])
                todo.append(r[0])
                rss += float(r[2])
                cpu += float(r[3])
    return rss / 1024, cpu


def run(cmd, cwd, env, log, timeout):
    """Runs one build at low priority, sampling its process tree. Returns seconds, timed_out, peak MB, mean CPU %."""
    samples = []
    start = time.time()
    with open(log, 'w') as out, open(str(log) + '.err', 'w') as err:
        p = subprocess.Popen(['nice', '-n', '10', *cmd], cwd=cwd, env=env, stdout=out, stderr=err, stdin=subprocess.DEVNULL)

        def watch():
            while p.poll() is None:
                samples.append(tree(p.pid))
                time.sleep(2)
        t = threading.Thread(target=watch, daemon=True)
        t.start()
        try:
            p.wait(timeout=timeout)
            timed_out = False
        except subprocess.TimeoutExpired:
            subprocess.run(['pkill', '-TERM', '-P', str(p.pid)])
            p.kill()
            timed_out = True
        t.join(timeout=5)
    mem = max((s[0] for s in samples), default=0.0)
    cpu = sum(s[1] for s in samples) / max(len(samples), 1)
    return round(time.time() - start, 1), timed_out, round(mem), round(cpu)


def usage(paths):
    """Adds up every usage line Codex wrote in these logs: one per model call."""
    tot = {'calls': 0, 'input': 0, 'cached': 0, 'output': 0}
    for path in paths:
        for line in Path(path).read_text(errors='replace').splitlines():
            if '"usage"' not in line:
                continue
            try:
                u = json.loads(line).get('usage')
            except ValueError:
                continue
            if isinstance(u, dict):
                tot['calls'] += 1
                tot['input'] += u.get('input_tokens', 0)
                tot['cached'] += u.get('cached_input_tokens', 0)
                tot['output'] += u.get('output_tokens', 0)
    return tot


# List prices per million tokens (fresh input, cached input, output), standard tier, read from the
# provider's pricing page on 7 December 2026. A call is priced by the model named beside its log.
MODEL_PRICES = {
    'gpt-6-astra': (10.0, 1.0, 50.0), 'gpt-6.2-astra': (8.0, 0.4, 40.0), 'gpt-6.2-sol': (2.0, 0.1, 10.0),
    'gpt-6-sol': (2.0, 0.2, 10.0), 'gpt-6.1-terra': (1.0, 0.05, 5.0), 'gpt-6-luna': (0.1, 0.01, 0.5),
}


def model_of(log):
    f = Path(log).with_suffix('.model')
    return f.read_text().strip() if f.exists() else 'default'


def price_of(model, price):
    p = MODEL_PRICES.get(model)
    return {'in': p[0], 'cached': p[1], 'out': p[2]} if p else price


def by_model(logs, price):
    """Tokens and dollars of these logs, each call at its own model's price."""
    out = {}
    for f in logs:
        m = model_of(f)
        t = usage([f])
        row = out.setdefault(m, {'calls': 0, 'stopped': 0, 'input': 0, 'cached': 0, 'output': 0, 'dollars': 0.0})
        if t['calls'] == 0:
            row['stopped'] += 1
            continue
        for k in ('calls', 'input', 'cached', 'output'):
            row[k] += t[k]
        pr = price_of(m, price)
        row['dollars'] += ((t['input'] - t['cached']) * pr['in'] + t['cached'] * pr['cached'] + t['output'] * pr['out']) / 1e6
    for row in out.values():
        row['dollars'] = round(row['dollars'], 2)
    return out


BUILD_MODEL = ''
ENGINE = [str(ROOT / 'medium')]


def dollars(t, price):
    fresh = t['input'] - t['cached']
    return round((fresh * price['in'] + t['cached'] * price['cached'] + t['output'] * price['out']) / 1e6, 2)


def size_of(folder, skip=('node_modules', 'dist', '.medium', '__pycache__')):
    files = [f for f in Path(folder).rglob('*') if f.is_file() and not any(s in f.parts for s in skip) and f.suffix not in ('.db', '.sqlite', '.sqlite3', '.log')]
    return {'files': len(files), 'bytes': sum(f.stat().st_size for f in files), 'lines': sum(f.read_text(errors='replace').count('\n') for f in files if f.suffix in ('.html', '.js', '.jsx', '.css', '.py', '.ts', '.tsx'))}


def react_project(work):
    """An empty Vite + React project from the local npm cache. False when the packages are not cached."""
    (work / 'package.json').write_text(json.dumps({'name': 'app', 'private': True, 'type': 'module', 'scripts': {'dev': 'vite', 'build': 'vite build', 'preview': 'vite preview'}}))
    r = subprocess.run(['npm', 'install', '--offline', '--no-audit', '--no-fund', 'react', 'react-dom', 'vite', '@vitejs/plugin-react'], cwd=work, capture_output=True, text=True)
    if r.returncode != 0:
        return False
    (work / 'vite.config.js').write_text("import { defineConfig } from 'vite'\nimport react from '@vitejs/plugin-react'\nexport default defineConfig({ plugins: [react()] })\n")
    (work / 'index.html').write_text('<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>App</title></head><body><div id="root"></div><script type="module" src="/src/main.jsx"></script></body></html>\n')
    (work / 'src').mkdir()
    (work / 'src/main.jsx').write_text("import { createRoot } from 'react-dom/client'\nimport App from './App.jsx'\ncreateRoot(document.getElementById('root')).render(<App />)\n")
    (work / 'src/App.jsx').write_text('export default function App() { return null }\n')
    return True


def build(target, brief, out, timeout, price):
    work = Path(tempfile.mkdtemp(prefix=f'medium-cost-{target}-'))
    env = {k: v for k, v in os.environ.items() if not k.startswith('MEDIUM_') and k != 'CLAUDECODE'}
    row = {'target': target, 'setup_seconds': 0.0}
    log = out / f'{target}.log'
    if target == 'engine':
        db = work / '.medium'
        db.mkdir()
        env.update(MEDIUM_DB=str(db / 'world.db'), MEDIUM_AGENT='codex')
        env.update(MEDIUM_HOME=str(ROOT), MEDIUM_SEED=str(ROOT / 'worlds/initial.json'))
        if BUILD_MODEL:
            env['MEDIUM_BUILD_MODEL'] = BUILD_MODEL
        secs, timed_out, mem, cpu = run([*ENGINE, 'ask', brief], ROOT, env, log, timeout)
        logs = sorted(db.glob('*.log'))
        row['calls_by_step'] = {name: len([1 for f in logs if f.name.startswith(name)]) for name in ('plan', 'ask', 'advise')}
        tokens = usage(logs)
        # a run the engine stopped before it answered (a second try beside a slow one, a timeout) wrote no
        # usage line, but its prompt was read and is billed: each is counted as one builder's input
        silent = [f for f in logs if usage([f])['calls'] == 0]
        told = usage([f for f in logs if '-b' in f.name])
        if silent and told['calls']:
            each = ((told['input'] - told['cached']) * price['in'] + told['cached'] * price['cached']) / 1e6 / told['calls']
            row['stopped_calls'] = len(silent)
            row['stopped_dollars_estimate'] = round(each * len(silent), 2)
        row['by_model'] = by_model(logs, price)
        try:
            row['engine'] = json.loads(log.read_text() or '{}')
        except ValueError:
            row['engine'] = {}
        e2 = dict(env)
        world = subprocess.run([*ENGINE, 'world'], env=e2, capture_output=True, text=True).stdout
        (out / 'engine.world.json').write_text(world)
        space = row['engine'].get('space')
        if space:
            subprocess.run([*ENGINE, 'see', space, '--width', '1600', '--out', str(out / 'engine.png')], env=e2, capture_output=True)
            nodes = json.loads(world).get('spaces', {}).get(space, {}) if world else {}
            row['size'] = {'files': 0, 'bytes': len(json.dumps(nodes)), 'lines': 0, 'entities': len(nodes)}
        keep = out / 'engine'
        shutil.rmtree(keep, ignore_errors=True)
        shutil.copytree(db, keep)
    else:
        if target == 'react':
            t0 = time.time()
            if not react_project(work):
                shutil.rmtree(work, ignore_errors=True)
                return {'target': target, 'skipped': 'React and Vite are not in the local npm cache, and this test downloads nothing'}
            row['setup_seconds'] = round(time.time() - t0, 1)
        cmd = ['codex', 'exec', '--json', '--skip-git-repo-check', '--ephemeral', '-s', 'workspace-write', '-C', str(work), f'{brief} {STACKS[target]}']
        secs, timed_out, mem, cpu = run(cmd, work, env, log, timeout)
        tokens = usage([log])
        row['size'] = size_of(work)
        keep = out / target
        shutil.rmtree(keep, ignore_errors=True)
        shutil.copytree(work, keep, ignore=shutil.ignore_patterns('node_modules'))
    row.update(seconds=secs, timed_out=timed_out, peak_memory_mb=mem, mean_cpu_percent=cpu, tokens=tokens, dollars=dollars(tokens, price))
    if row.get('by_model'):
        # each call at its own model's price; a stopped call as that model's average input
        total = 0.0
        for m, r in row['by_model'].items():
            pr = price_of(m, price)
            each = ((r['input'] - r['cached']) * pr['in'] + r['cached'] * pr['cached']) / 1e6 / r['calls'] if r['calls'] else 0.0
            r['stopped_dollars_estimate'] = round(each * r['stopped'], 2)
            total += r['dollars']
        row['dollars'] = round(total, 2)
        row['stopped_dollars_estimate'] = round(sum(r['stopped_dollars_estimate'] for r in row['by_model'].values()), 2)
    shutil.rmtree(work, ignore_errors=True)
    return row


def report(out, price):
    rows = [json.loads(f.read_text()) for f in sorted(out.glob('*.result.json'))]
    order = {'engine': 0, 'html': 1, 'react': 2, 'python': 3}
    rows.sort(key=lambda r: order.get(r['target'], 9))
    names = {'engine': 'The engine', 'html': 'One HTML file', 'react': 'React + Vite', 'python': 'Python (standard library)'}
    lines = ['| | Seconds | Model calls | Fresh input | Cached input | Output | Cost | Peak memory | Mean CPU |', '|---|---:|---:|---:|---:|---:|---:|---:|---:|']
    for r in rows:
        if 'skipped' in r:
            lines.append(f"| {names.get(r['target'], r['target'])} | skipped: {r['skipped']} | | | | | | | |")
            continue
        t = r['tokens']
        lines.append(f"| {names.get(r['target'], r['target'])} | {r['seconds']:.0f}{' (stopped)' if r['timed_out'] else ''} | {t['calls']} | {t['input'] - t['cached']:,} | {t['cached']:,} | {t['output']:,} | ${r['dollars']:.2f} | {r['peak_memory_mb']:,} MB | {r['mean_cpu_percent']}% |")
    for r in rows:
        if r.get('stopped_calls'):
            lines.append(f"\n{names.get(r['target'], r['target'])}: {r['stopped_calls']} more calls were stopped before they reported usage; their input is billed and is not in the table, about ${r['stopped_dollars_estimate']:.2f} more.")
    text = '\n'.join(lines) + f"\n\nPrices per million tokens: ${price['in']} fresh input, ${price['cached']} cached input, ${price['out']} output. Mean CPU is of one core (100% is one core busy). One run each, one at a time.\n"
    (out / 'summary.md').write_text(text)
    print(text)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('label')
    ap.add_argument('--brief', default='crm', choices=sorted(BRIEFS))
    ap.add_argument('--targets', default='engine,html,react,python')
    ap.add_argument('--timeout', type=int, default=1500)
    ap.add_argument('--build-model', default='', help="the engine's builders run on this smaller model")
    ap.add_argument('--price-in', type=float, default=10.0)
    ap.add_argument('--price-cached', type=float, default=1.0)
    ap.add_argument('--price-out', type=float, default=50.0)
    ap.add_argument('--bin', default='', help='an engine built earlier, to compare with')
    ap.add_argument('--report', action='store_true')
    a = ap.parse_args()
    price = {'in': a.price_in, 'cached': a.price_cached, 'out': a.price_out}
    global BUILD_MODEL, ENGINE
    if a.bin:
        ENGINE = [a.bin]
    BUILD_MODEL = a.build_model
    out = ROOT / 'evals/results/cost' / a.label
    out.mkdir(parents=True, exist_ok=True)
    if not a.report:
        (out / 'brief.txt').write_text(BRIEFS[a.brief] + '\n')
        for target in a.targets.split(','):
            done = out / f'{target}.result.json'
            if done.exists():
                continue
            row = build(target, BRIEFS[a.brief], out, a.timeout, price)
            row['brief'] = a.brief
            done.write_text(json.dumps(row, indent=1))
            print(json.dumps({k: v for k, v in row.items() if k != 'engine'}), flush=True)
    report(out, price)


if __name__ == '__main__':
    main()
