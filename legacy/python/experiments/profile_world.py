"""Small sequential measurements. No listeners or background workers."""
import json
import resource
import sys
import time
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from kernel import ROOT,project
world=json.loads((ROOT/'examples/initial.json').read_text())
for s,n in world['spaces'].items():
    start=time.perf_counter()
    old=project(n)
    binding={'origin':'phase','plan':'hires','orbit':'ratio','studio':'step0'}[s]
    n[binding]['value']+=1
    new=project(n)
    diff=sum(old[i]!=new[i] for i in old)
    print(f'{s}: {len(n)} entities, {diff} changed, two projections {(time.perf_counter()-start)*1000:.2f} ms')
usage=resource.getrusage(resource.RUSAGE_SELF)
rss=usage.ru_maxrss/(1048576 if sys.platform=='darwin' else 1024)
print(f'Process peak RSS {rss:.1f} MiB; user CPU {usage.ru_utime:.3f}s; system CPU {usage.ru_stime:.3f}s')
