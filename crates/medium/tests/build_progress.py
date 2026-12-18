"""Local build with a simulated planner and a builder that needs one repair."""
import json, sqlite3, tempfile, time, subprocess
from pathlib import Path
engine=Path('target/release/medium').resolve()
seed=Path('worlds/initial.json').resolve()
with tempfile.TemporaryDirectory() as t:
    root=Path(t)
    harness=root/'claude'
    harness.write_text('''#!/bin/sh
case "$2" in
"You plan;"*)
    echo '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"{\\"regions\\":["}}}'
    /bin/sleep 1.4
    msg='{"title":"Sales","root_layout":"row","regions":[{"id":"clients","title":"Customers","role":"list","brief":"Show clients"},{"id":"deals","title":"Open deals","role":"list","brief":"Show deals"}]}' ;;
*"building one region"*)
    case "$2" in
        *"You are 'ada'"*) part=clients ;;
        *) part=deals ;;
    esac
    echo "$part" >> order
    if [ "$part" = clients ] && [ ! -f first ];then
        echo test > first
        msg='[{"op":"create","id":"bad","node":{"kind":"text","in":"r_clients","text":"Wrong"}}]'
    else
        msg='[{"op":"create","id":"'"${part}"'_text","node":{"kind":"text","in":"r_'"${part}"'","text":"Ready","size":14}}]'
    fi
    printf '%s' "$msg" | /usr/bin/python3 -c 'import json,sys; print(json.dumps(dict(type="stream_event",event=dict(delta=dict(type="text_delta",text=sys.stdin.read())))))'
    /bin/sleep 1.7 ;;
*) msg='{}' ;;
esac
printf '%s' "$msg" | /usr/bin/python3 -c 'import json,sys;print(json.dumps(dict(type="result",result=sys.stdin.read())))'
''')
    harness.chmod(0o700)
    env=dict(HOME=t,PATH=t,MEDIUM_HOME=t,MEDIUM_DB=str(root/'db'),MEDIUM_SEED=str(seed),MEDIUM_AGENT='claude',MEDIUM_CRITIC='off',KITSUNE_PARALLELISM='1')
    proc=subprocess.Popen([engine,'ask','Build a sales CRM and invoice dashboard'],cwd=t,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    steps=[]
    try:
        start=time.monotonic()
        while not (root/'db').exists() and proc.poll() is None and time.monotonic()-start<4:
            time.sleep(.08)
        time.sleep(.15)
        if proc.poll() is not None:print(proc.stdout.read()[:420])
        c=sqlite3.connect('file:'+t+'/db?mode=ro',uri=True)
        while proc.poll() is None and time.monotonic()-start<22:
            for row in c.execute('select author,title,status,detail from build_feed'):
                if row not in steps:steps.append(row)
            time.sleep(.2)
        out=proc.communicate(timeout=2)[0].decode()
        print(out[:490],steps[:14])
        assert proc.returncode==0
        assert (root/'order').read_text().splitlines()[:3]==['clients','deals','clients']
        assert any(s[2]=='retry' for s in steps)
        assert any('Adding labels' in s[3] for s in steps),steps
        assert not c.execute('select * from build_feed').fetchall()
    finally:
        if proc.poll() is None:proc.terminate();proc.wait()
