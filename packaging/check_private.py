#!/usr/bin/env python3
"""Fails when a file in the repository holds something that should not be published: a home folder's path, a
description of somebody's computer, a personal address, or a key. It reads every tracked file, databases and
raw logs too.

    python3 packaging/check_private.py             the files as they are now
    python3 packaging/check_private.py --history   every version of every file reachable from HEAD

It finds patterns, so a pass is not proof: read new logs and look at new pictures yourself.
"""
import re
import subprocess
import sys

LOOK_FOR = {
    # `someone` is the stand-in the recorded trials use
    'home folder': rb'/Users/(?!someone\b|Shared\b|runner\b)[A-Za-z][\w.-]+|/home/(?!someone\b|runner\b)[a-z][\w.-]+/|-Users-(?!someone\b)[a-z]\w+-',
    'personal temporary folder': rb'/var/folders/\w\w/(?!xx)_?\w{20,}',
    'personal address': rb'(?i)[\w.+-]+@(?:gmail|outlook|hotmail|icloud|yahoo)\.com\b',
    'computer': rb'(?i)\bapple m\d\b|\bm[1-9] (?:pro|max|ultra)\b|\b\d+[ -](?:physical |logical |cpu |performance |efficiency )?cores\b|\b\d+ ?(?:gb|gib) (?:of )?(?:ram|memory|unified memory)\b',
    'key': rb'\bsk-(?:ant-|proj-)?[A-Za-z0-9_-]{24,}|\bgh[pousr]_[A-Za-z0-9]{30,}|\bgithub_pat_\w{30,}|\bAKIA[0-9A-Z]{16}\b|\bxox[abp]-[A-Za-z0-9-]{20,}|-----BEGIN [A-Z ]*PRIVATE KEY-----|\b[sr]k_live_\w{10,}|\bAIza[\w-]{35}\b',
}
LOOK_FOR = {name: re.compile(pattern) for name, pattern in LOOK_FOR.items()}


def git(*args):
    return subprocess.run(['git', *args], check=True, capture_output=True).stdout


def now():
    for name in git('ls-files', '-z', '--cached', '--others', '--exclude-standard').decode().split('\0')[:-1]:
        try:
            with open(name, 'rb') as f:
                yield name, f.read()
        except FileNotFoundError:
            pass  # deleted, and not committed yet


def history():
    for line in git('rev-list', '--objects', 'HEAD').decode().splitlines():
        sha, _, name = line.partition(' ')
        if name and git('cat-file', '-t', sha).strip() == b'blob':
            yield f'{name} ({sha[:8]})', git('cat-file', 'blob', sha)


def main():
    found = read = 0
    for name, data in history() if '--history' in sys.argv[1:] else now():
        read += 1
        for what, pattern in LOOK_FOR.items():
            hits = [m.start() for m in pattern.finditer(data)]
            if hits:
                found += 1
                # where, never what: this is printed in public logs
                line = data.count(b'\n', 0, hits[0]) + 1
                print(f'{name}: {what}, {len(hits)} time(s), first on line {line}')
    print(f'{read} files read, {found} to look at')
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
