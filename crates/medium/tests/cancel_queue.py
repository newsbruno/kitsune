"""Simulated cancellation across isolated workspaces. Run from repository root."""
from shared_queue import ENGINE, Path, prepare, subprocess, tempfile, time, json
with tempfile.TemporaryDirectory() as tmp:
 root=Path(tmp)
 first,second,third=(prepare(root,x) for x in ('first','second','third'))
 def run(c):
    return subprocess.Popen([ENGINE,"work"],stdout=subprocess.PIPE,**c)
 def snapshot():
    return json.loads(subprocess.check_output([ENGINE,"scheduler"],timeout=4,**first))
 a=run(first)
 for i in range(40):
    if (root/'events').exists(): break
    time.sleep(.05)
 assert (root/'events').exists()
 b=run(second)
 time.sleep(.1)
 q=snapshot()
 assert b.pid in q['waiting'],q
 b.terminate()
 b.wait(timeout=3)
 assert json.loads(a.communicate(timeout=6)[0])['jobs']==1
 assert (root/'events').read_text().splitlines()==['start','end']
 print("Queued job cancelled, previous job saved once.")
 c=run(third)
 for i in range(40):
    if (root/'events').read_text().count('start')==2:break
    time.sleep(.05)
 assert (root/'events').read_text().count('start')==2
 c.terminate()
 c.wait(timeout=3)
 time.sleep(1)
 assert (root/'events').read_text().splitlines()==['start','end','start']
 final=snapshot()
 assert not final['queued'] and not final['active'],final
 print("Stopped agent group, recovered both slots.")
