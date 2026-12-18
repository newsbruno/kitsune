"""Repeatable agent-interface trials in a disposable world."""
import json
import os
import subprocess
import tempfile
import time
from pathlib import Path
from kernel import ROOT

def evaluate():
    with tempfile.TemporaryDirectory() as tmp:
        env=dict(os.environ,MEDIUM_DB=str(Path(tmp)/'world.sqlite'))
        calls=errors=0
        start=time.perf_counter()
        def run(*args,data=None,fail=False):
            nonlocal calls,errors
            calls+=1
            p=subprocess.run([str(ROOT/'medium'),*args],input=json.dumps(data) if data else None,
                             capture_output=True,text=True,env=env,cwd=ROOT)
            assert (p.returncode!=0)==fail,(args,p.stderr)
            if fail:
                errors+=1
                assert 'error' in json.loads(p.stderr)
                return
            return p.stdout if args[0]=='export' else json.loads(p.stdout)
        rev=run('discover')['revision']
        def apply(*ops,fail=False,base=None):
            nonlocal rev
            response=run('apply',data=dict(base=rev if base is None else base,author='trial',ops=ops),fail=fail)
            if not fail:rev=response['revision']
        def activate(space,i):
            apply(dict(op='activate',space=space,id=i))
        def inspect(space,i):
            return run('inspect',space,i)['nodes'][i]['resolved']
        activate('plan','hires_more')
        assert inspect('plan','net')['value']==24000
        before=inspect('orbit','wave1')['h']
        activate('orbit','change')
        assert before!=inspect('orbit','wave1')['h']
        activate('studio','step0_label')
        assert inspect('studio','summary')['text']=='1 / 3 complete'
        apply(dict(op='register',space='studio',name='checkpoints',description='Three editable checkpoint states with progress'))
        assert run('discover')['library']['checkpoints']['version']==1
        apply(dict(op='use',space='release',name='checkpoints'))
        activate('release','step1_label')
        assert inspect('release','summary')['text']=='2 / 3 complete'
        assert inspect('studio','summary')['text']=='1 / 3 complete'
        old=rev
        apply(dict(op='create',space='origin',id='release_link',node=dict(kind='text',x=500,y=480,text='Release review',action=['go','release'])))
        assert inspect('origin','release_link')['action']==['go','release']
        apply(dict(op='restore',revision=old))
        assert 'release_link' not in run('list','origin')['ids']
        # Unrelated trial: photographic exposure time for a neutral-density filter.
        apply(dict(op='space',space='exposure'),dict(op='create',space='exposure',id='factor',node=dict(kind='state',value=64)),
              dict(op='create',space='exposure',id='seconds',node=dict(kind='text',text=['*',0.25,['@','factor','value']])))
        assert inspect('exposure','seconds')['text']==16
        assert '<text' in run('export','exposure')
        for fields in [dict(x='invalid'),dict(size=-5),dict(text=['@','seconds','text']),dict(text=['exec','whoami'])]:
            apply(dict(op='patch',space='exposure',id='seconds',fields=fields),fail=True)
        apply(dict(op='delete',space='exposure',id='factor'),fail=True)
        apply(dict(op='space',space='should_rollback'),dict(op='grant',space='plan',id='sales'),fail=True)
        apply(dict(op='space',space='stale'),base=0,fail=True)
        assert run('discover')['revision']==rev and 'should_rollback' not in run('discover')['spaces']
        print(f'{calls} CLI operations; {errors} deliberate rejections; revision {rev}; {time.perf_counter()-start:.2f}s elapsed; restart persistence exercised on every call')
if __name__=='__main__':evaluate()
