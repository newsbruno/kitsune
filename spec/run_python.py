"""Runs spec/conformance/*.json against the Python prototype kernel.

Each case starts from spec/fixtures/prototype-world.json in a temporary database.
The same files will be run against the Rust kernel; see spec/README.md for the step vocabulary.
"""
import importlib.util
import json
import sqlite3
import sys
import tempfile
from importlib.machinery import SourceFileLoader
from pathlib import Path

sys.dont_write_bytecode = True
SPEC = Path(__file__).resolve().parent
LEGACY = SPEC.parent / 'legacy/python'
sys.path.insert(0, str(LEGACY))
import kernel  # noqa: E402

_loader = SourceFileLoader('medium_cli', str(LEGACY / 'medium'))
_cli = importlib.util.module_from_spec(importlib.util.spec_from_loader('medium_cli', _loader))
_loader.exec_module(_cli)

REJECTED = (ValueError, TypeError, LookupError, ArithmeticError, RecursionError)
FIXTURE = (SPEC / 'fixtures/prototype-world.json').read_text()


def same(a, b):
    if type(a) in (int, float) and type(b) in (int, float):
        return abs(a - b) <= 1e-9 * max(1, abs(a), abs(b))
    return a == b


def run_case(case, legacy=True):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / 'world.sqlite'
        seed = sqlite3.connect(path)
        seed.execute('create table revisions (rev integer primary key, author text, note text, world text)')
        seed.execute('insert into revisions values(0,?,?,?)', ('engine', 'fixture', FIXTURE))
        seed.commit()
        seed.close()
        db = kernel.connect(path)
        names = {}

        def sub(v):
            if isinstance(v, str) and v.startswith('$') and v[1:] in names:
                return names[v[1:]]
            if isinstance(v, list):
                return [sub(x) for x in v]
            if isinstance(v, dict):
                return {k: sub(x) for k, x in v.items()}
            return v

        def resolved(s):
            return kernel.project(kernel.read(db)[1]['spaces'][s['space']])[s['id']][s['field']]

        def attempt(make_request, fails):
            before = kernel.read(db)
            try:
                kernel.commit(db, make_request(before[0]))
                ok = True
            except REJECTED:
                ok = False
            assert ok != fails, 'expected ' + ('rejection' if fails else 'success')
            if fails:
                assert kernel.read(db) == before, 'a rejected batch changed the world'

        try:
            for n, s in enumerate(case['steps']):
                where = f"{case['name']} step {n}"
                try:
                    if s.get('legacy_only') and not legacy:
                        continue
                    if 'apply' in s:
                        ops = sub(s['apply'])
                        attempt(lambda rev: {'base': sub(s['base']) if 'base' in s else rev, 'author': 'spec', 'ops': ops},
                                s.get('fails', False))
                    elif 'apply_raw' in s:
                        attempt(lambda rev: json.loads(s['apply_raw'].replace('$BASE', str(rev))), True)
                    elif 'mark' in s:
                        names[s['mark']] = kernel.head(db)
                    elif 'capture' in s:
                        names[s['capture']] = resolved(s)
                    elif 'expect' in s:
                        got = resolved(s['expect'])
                        if 'equals' in s:
                            want = sub(s['equals'])
                            assert same(got, want), f'got {got!r}, want {want!r}'
                        if 'differs_from' in s:
                            assert not same(got, names[s['differs_from']]), f'still {got!r}'
                    elif 'expect_ids' in s:
                        ids = set(kernel.read(db)[1]['spaces'][s['expect_ids']])
                        assert set(s.get('has', [])) <= ids and not set(s.get('lacks', [])) & ids, sorted(ids)[:20]
                    elif 'expect_spaces' in s:
                        spaces = set(kernel.read(db)[1]['spaces'])
                        e = s['expect_spaces']
                        assert set(e.get('has', [])) <= spaces and not set(e.get('lacks', [])) & spaces, spaces
                    elif 'expect_library' in s:
                        lib = kernel.read(db)[1]['library']
                        for k, v in s['expect_library'].items():
                            assert lib[k]['version'] == v, lib.get(k)
                    elif 'export' in s:
                        out = _cli.svg(kernel.read(db)[1]['spaces'][s['export']])
                        assert s['contains'] in out
                    elif 'expect_retained_revisions' in s:
                        count = db.execute('select count(*) from revisions').fetchone()[0]
                        assert count == s['expect_retained_revisions'], count
                    else:
                        raise AssertionError('unknown step ' + json.dumps(s))
                except AssertionError as exc:
                    raise AssertionError(f'{where}: {exc}') from None
        finally:
            db.close()


def main():
    failed = total = 0
    for path in sorted((SPEC / 'conformance').glob('*.json')):
        for case in json.loads(path.read_text()):
            if case.get('v2_only'):
                continue
            total += 1
            try:
                run_case(case)
            except AssertionError as exc:
                failed += 1
                print(f'FAIL {path.name}: {exc}')
    print(f'{total - failed}/{total} conformance cases pass on the Python prototype')
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
