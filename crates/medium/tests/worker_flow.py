"""Offline smoke test. Run from the repository root after ./build."""
import json
import sqlite3
import subprocess
import tempfile
from pathlib import Path

ENGINE = Path("target/release/medium").resolve()
WORKERS = ("alpha", "beta", "gamma")


def check(directory, limit):
    # The child PATH contains only this stub. No installed AI CLI can run.
    stub = directory / "claude"
    stub.write_text("""#!/bin/sh
echo start >> "$HOME/events"
/bin/sleep 0.35
echo end >> "$HOME/events"
echo '{"type":"result","structured_output":{"answer":"Verified"}}'
""")
    stub.chmod(0o700)
    nodes = {}
    for name in WORKERS:
        nodes[name] = dict(kind="worker", mode="answer", harness="claude")
        fields = dict(request=["list", 1, "hello"], status="idle",
                      steps=["list"], output="", error="")
        for field, value in fields.items():
            nodes[f"{name}.{field}"] = dict(kind="state", value=value)
    seed = directory / "seed"
    seed.write_text(json.dumps(dict(version=1, spaces={"origin": nodes}, library={})))
    database = directory / "test.db"
    env = dict(PATH=str(directory), HOME=str(directory), MEDIUM_DB=str(database),
               MEDIUM_HOME=str(directory), MEDIUM_SEED=str(seed),
               KITSUNE_PARALLELISM=str(limit))

    def run(command):
        return json.loads(subprocess.check_output([ENGINE, command], env=env,
                          cwd=directory, text=True, timeout=15))

    run("staff")
    db = sqlite3.connect(database)
    try:
        db.executemany("insert into allow values('origin',?,'claude','answer','',1,0)",
                       [(name,) for name in WORKERS])
        db.commit()
        assert run("work")["jobs"] == len(WORKERS)
        assert db.execute("select count(*) from live").fetchone() == (0,)
        assert db.execute("select count(*) from log where ops like '%Verified%'").fetchone() == (3,)
    finally:
        db.close()
    peak = active = 0
    for line in (directory / "events").read_text().splitlines():
        active += 1 if line == "start" else -1
        peak = max(peak, active)
    assert active == 0 and peak <= limit
    print(f"3 results committed, limit {limit}, peak {peak}, no leftover live values")


if __name__ == "__main__":
    for cap in (1, 2):
        with tempfile.TemporaryDirectory() as tmp:
            check(Path(tmp), cap)
