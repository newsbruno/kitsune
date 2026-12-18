"""Two series of evals/cost.py side by side, with the marks evals/grade.py gave them.

  python3 evals/compare.py base-2026-12-16 after-2026-12-16 [brief ...]
"""
import glob
import json
import os
import sqlite3
import statistics
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "results", "cost")


def read(label, brief):
    d = os.path.join(ROOT, f"{label}-{brief}")
    at = os.path.join(d, "engine.result.json")
    if not os.path.exists(at):
        return None
    r = json.load(open(at))
    e, t = r.get("engine", {}), r["tokens"]
    commands = 0
    for log in glob.glob(os.path.join(d, "engine", "*.log")):
        for line in open(log, errors="replace"):
            commands += '"item.completed"' in line and '"command_execution"' in line
    refused = 0
    db = os.path.join(d, "engine", "world.db")
    if os.path.exists(db):
        refused = sqlite3.connect(db).execute("select count(*) from activity where kind='refused'").fetchone()[0]
    g = os.path.join(d, "grade.json")
    g = json.load(open(g)) if os.path.exists(g) else {}
    return {"seconds": r["seconds"], "dollars": r["dollars"], "calls": sum(r["calls_by_step"].values()), "input": t["input"], "output": t["output"],
            "plan s": e.get("plan_seconds"), "build s": e.get("build_seconds"), "refused": refused, "commands run": commands,
            "met": g.get("score"), "of": g.get("of"), "look": g.get("look")}


def main():
    before, after, *briefs = sys.argv[1:]
    briefs = briefs or sorted(os.path.basename(p)[len(before) + 1:] for p in glob.glob(os.path.join(ROOT, before + "-*")))
    pairs = [(b, read(before, b), read(after, b)) for b in briefs]
    for b, x, y in pairs:
        print(f"\n{b}")
        for k in (x or y or {}):
            print(f"  {k:13}{str((x or {}).get(k)):>12}{str((y or {}).get(k)):>12}")
    both = [(x, y) for _, x, y in pairs if x and y]
    if both:
        print(f"\nmedian of {len(both)}")
        for k in ("seconds", "dollars", "input", "output"):
            m, n = statistics.median(x[k] for x, _ in both), statistics.median(y[k] for _, y in both)
            print(f"  {k:13}{m:>12,.2f}{n:>12,.2f}   {100 * (n / m - 1):+.0f}%")


main()
