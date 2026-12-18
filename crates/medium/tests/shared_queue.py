"""Verify two independent runners cooperate, without credentials or AI calls."""
import json
import sqlite3
import subprocess
import tempfile
import time
from pathlib import Path

ENGINE = Path("target/release/medium").resolve()


def prepare(root, name):
    home = root / name
    home.mkdir()
    stub = home / "claude"
    stub.write_text("""#!/bin/sh
echo start >> "$HOME/../events"
/bin/sleep 0.9
echo end >> "$HOME/../events"
echo '{"type":"result","structured_output":{"answer":"ok"}}'
""")
    stub.chmod(0o700)
    nodes = {"test": dict(kind="worker", mode="answer", harness="claude")}
    fields = dict(request=["list", 1, "sample"], status="idle",
                  steps=["list"], output="", error="")
    for key, value in fields.items():
        nodes[f"test.{key}"] = dict(kind="state", value=value)
    seed = home / "seed"
    seed.write_text(json.dumps(dict(version=1, spaces={"origin": nodes}, library={})))
    db = home / "db"
    # The only executable on PATH is the disposable stub above.
    env = dict(PATH=str(home), HOME=str(home), MEDIUM_DB=str(db), MEDIUM_HOME=str(home),
               MEDIUM_SEED=str(seed), KITSUNE_PARALLELISM="1")
    subprocess.check_output([ENGINE, "staff"], cwd=home, env=env, timeout=5)
    conn = sqlite3.connect(db)
    conn.execute("insert into allow values('origin','test','claude','answer','',1,0)")
    conn.commit()
    conn.close()
    return dict(cwd=home, env=env)


def run(root):
    a, b = (prepare(root, n) for n in ("one", "two"))
    events = root / "events"
    processes = []

    def start(config):
        p = subprocess.Popen([ENGINE, "work"], stdout=subprocess.PIPE, **config)
        processes.append(p)
        return p

    def snapshot():
        return json.loads(subprocess.check_output([ENGINE, "scheduler"], timeout=4, **a))

    try:
        first = start(a)
        deadline = time.monotonic() + 5
        while not events.exists() and time.monotonic() < deadline:
            time.sleep(.05)
        assert events.exists()
        second = start(b)
        time.sleep(.2)
        state = snapshot()
        assert state["active"] == 1 and second.pid in state["waiting"], state
        for p in (first, second):
            assert json.loads(p.communicate(timeout=8)[0])["jobs"] == 1
        assert events.read_text().splitlines() == ["start", "end", "start", "end"]
        end = snapshot()
        assert first.pid not in end["waiting"] and second.pid not in end["waiting"]
        print("Two independent worlds shared one slot. Both completed in order.")
    finally:
        for p in processes:
            if p.poll() is None:
                p.terminate()
                p.wait(timeout=4)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        run(Path(directory))
