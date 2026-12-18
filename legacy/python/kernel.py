"""Computational Medium v1. The database is the rendezvous point for all clients."""
import copy
import json
import math
import operator
import os
import re
import sqlite3
from pathlib import Path

ROOT = Path(__file__).resolve().parent
ID = re.compile(r'[a-zA-Z][a-zA-Z0-9_.-]{0,63}')
OPS = {'+':operator.add, '-':operator.sub, '*':operator.mul, '/':operator.truediv,
       'min':min, 'max':max, 'sin':math.sin, 'cos':math.cos, 'round':round,
       'eq':operator.eq, 'if':lambda c,a,b: a if c else b, 'cat':lambda *args: ''.join(map(str,args))}
FIELDS = {'kind','x','y','w','h','size','color','text','value','action','label','width'}
KINDS = ('text','rect','ellipse','line','state')

def check(ok, msg):
    if not ok:
        raise ValueError(msg)

def ident(s):
    check(isinstance(s,str) and ID.fullmatch(s), 'invalid identifier')
    return s

def number(v):
    return type(v) in (int,float) and math.isfinite(v) and abs(v)<=10000000

def expression(expr, get, depth=0):
    check(depth < 40, 'expression depth limit')
    if not isinstance(expr,list):
        check(number(expr) or isinstance(expr,str) and len(expr)<=1024 or type(expr) is bool,'invalid literal')
        return expr
    check(1<=len(expr)<=12 and isinstance(expr[0],str),'invalid expression')
    op,*args = expr
    if op=='@':
        check(len(args)==2,'reference needs id and field')
        return get(ident(args[0]),ident(args[1]))
    check(op in OPS,'unknown operator '+op)
    vals=[expression(a,get,depth+1) for a in args]
    if op not in ('if','cat','eq'):
        check(all(number(v) for v in vals),'numeric operands required')
    if op in ('+','-','*','/','min','max','eq'):
        check(len(vals)==2,'expected two operands')
    if op in ('sin','cos','round'):
        check(len(vals)==1,'expected one operand')
    result=OPS[op](*vals)
    return expression(result,get,depth+1)

def project(nodes):
    check(isinstance(nodes,dict) and len(nodes)<=4096,'entity limit')
    cache,active={},set()
    def get(i,k):
        key=(i,k)
        if key not in cache:
            check(key not in active and len(active)<64,'dependency cycle or depth limit')
            check(i in nodes and k in nodes[i] and k!='action','missing property '+i+'.'+k)
            active.add(key)
            cache[key]=expression(nodes[i][k],get)
            active.remove(key)
        return cache[key]
    result={}
    for i,n in nodes.items():
        ident(i)
        check(isinstance(n,dict) and set(n)<=FIELDS and n.get('kind') in KINDS,'invalid node '+i)
        row={k:get(i,k) for k in n if k!='action'}
        for k in ('x','y','h','w','size','width'):
            if k in row:
                check(number(row[k]),'invalid geometry '+i)
        check(1<=row.get('size',16)<=160 and 0<row.get('width',1)<=32,'invalid stroke or type size')
        if row['kind'] in ('rect','ellipse'):
            check(row.get('w',0)>=0 and row.get('h',0)>=0,'negative dimensions')
        check(re.fullmatch(r'#[a-fA-F0-9]{6}',str(row.get('color','#ffffff'))),'invalid color')
        if 'action' in n:
            a=n['action']
            check(isinstance(a,list) and a,'invalid action')
            if a[0]=='set':
                check(len(a)==3 and a[1] in nodes and 'value' in nodes[a[1]],'invalid action target')
                expression(a[2],get)
            else:
                check(len(a)==2 and a[0]=='go','unknown action')
                ident(a[1])
            row['action']=a
        result[i]=row
    return result

def validate(w):
    check(set(w)=={'version','spaces','library'} and w['version']==1,'unsupported world')
    check('origin' in w['spaces'] and len(w['spaces'])<=64 and len(w['library'])<=64,'space or capability limit')
    for space,nodes in w['spaces'].items():
        ident(space)
        for n in project(nodes).values():
            if n.get('action',[None])[0]=='go':
                check(n['action'][1] in w['spaces'],'unknown destination')
    check(len(json.dumps(w))<=2_000_000,'world size limit')

def connect(path=None):
    path=Path(path or os.getenv('MEDIUM_DB') or ROOT/'.medium/world.sqlite')
    path.parent.mkdir(parents=True,exist_ok=True)
    db=sqlite3.connect(path,timeout=3)
    db.execute('create table if not exists revisions (rev integer primary key, author text, note text, world text)')
    if not db.execute('select 1 from revisions limit 1').fetchone():
        w=json.loads((ROOT/'examples/initial.json').read_text())
        validate(w)
        with db:
            db.execute('insert or ignore into revisions values(0,?,?,?)',('engine','First light',json.dumps(w)))
    return db

def head(db):
    return db.execute('select max(rev) from revisions').fetchone()[0]

def read(db,rev=None):
    rev=head(db) if rev is None else rev
    row=db.execute('select world from revisions where rev=?',(rev,)).fetchone()
    check(row,'revision unavailable')
    return rev,json.loads(row[0])

def edit(w,o):
    kind=o['op']
    if kind=='space':
        name=ident(o['space'])
        check(name not in w['spaces'],'space exists')
        w['spaces'][name]={}
        return
    if kind=='use':
        name=ident(o['space'])
        check(name not in w['spaces'],'destination exists')
        w['spaces'][name]=copy.deepcopy(w['library'][o['name']]['nodes'])
        return
    nodes=w['spaces'][o['space']]
    if kind=='register':
        name=ident(o['name'])
        desc=o['description']
        check(isinstance(desc,str) and 0<len(desc)<=500,'description required')
        old=w['library'].get(name,{})
        w['library'][name]={'version':old.get('version',0)+1,'description':desc,'nodes':copy.deepcopy(nodes)}
        return
    i=ident(o['id'])
    if kind=='create':
        check(i not in nodes,'id exists')
        nodes[i]=o['node']
    elif kind=='patch':
        nodes[i].update(o['fields'])
    elif kind=='delete':
        del nodes[i]
    elif kind=='activate':
        a=nodes[i]['action']
        check(a[0]=='set','navigation belongs to viewer')
        view=project(nodes)
        nodes[a[1]]['value']=expression(a[2],lambda key,field:view[key][field])
    else:
        raise ValueError('unknown operation')

def commit(db,request):
    with db:
        db.execute('begin immediate')
        rev,w=read(db)
        check(type(request['base']) is int and request['base']==rev,'revision conflict; inspect and retry')
        author=ident(request['author'])
        batch=request['ops']
        check(isinstance(batch,list) and 1<=len(batch)<=512,'batch size must be 1..512')
        for o in batch:
            if o['op']=='restore':
                check(len(batch)==1,'restore must stand alone')
                _,w=read(db,o['revision'])
            else:
                edit(w,o)
        validate(w)
        note=', '.join(' '.join(str(o.get(k,'')) for k in ('op','space','id')).strip() for o in batch[-3:])
        db.execute('insert into revisions values(?,?,?,?)',(rev+1,author,note,json.dumps(w,separators=(',',':'))))
        db.execute('delete from revisions where rev < ?',(rev+1-31,))
    return rev+1
