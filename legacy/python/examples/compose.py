"""Authoring example. Emits plain portable objects, without kernel imports."""
import json
import math
from pathlib import Path
C='#81e5c3'
G='#80918b'
W='#e8efeb'
V='#b19afa'

def title(s,x,y,size=16,color=W,**kw):
    return dict(kind='text',text=s,x=x,y=y,size=size,color=color,**kw)
def line(x,y,w,h,color,width=1):
    return dict(kind='line',x=x,y=y,w=w,h=h,color=color,width=width)
def ref(i):
    return ['@',i,'value']
def add(i,d):
    return ['set',i,['+',ref(i),d]]
def value(v):
    return dict(kind='state',value=v)
def header(name,subtitle):
    return {'title':title(name,64,65,36),'subtitle':title(subtitle,65,122,16,G),
            'back':title('←  Observatory',64,486,15,C,action=['go','origin'])}
home={'title':title('Observatory',56,49,39),
      'hint':title('Select a field to enter its computation.',58,112,16,G),
      'phase':value(0),
      'rotate':title('↻  Turn the field',570,440,16,C,action=add('phase',0.25))}
for i,(space,name,desc,col) in enumerate([('plan','Capital','Revenue, cost and hiring',C),('orbit','Orbit','Harmonic motion',V),('studio','Studio','Project checkpoints','#f4ae70')]):
    y=202+98*i
    home[space+'_mark']=line(58,y+5,0,48,col,3)
    home[space]=title(name+'   ↗',77,y,24,W,action=['go',space])
    home[space+'_desc']=title(desc,78,y+40,14,G,action=['go',space])
for i in range(120):
    angle=2*math.pi*i/120
    def pt(a,axis):
        k=0 if axis=='x' else math.pi/2
        return ['+',632 if axis=='x' else 271,['+',47*math.cos(a+k),['*',68,['cos',['+',2*a-k+0.55,ref('phase')]]]]]
    x,y=pt(angle,'x'),pt(angle,'y')
    b=angle+2*math.pi/120
    home['strand'+str(i)]=line(x,y,['-',pt(b,'x'),x],['-',pt(b,'y'),y],['#60c5ad','#6779c9','#a693dc'][i//40],4)
plan=header('Capital','Monthly operating model  /  illustrative USD')
for i,(key,name,v,step) in enumerate([('sales','Revenue',80000,5000),('cost','Operating costs',38000,2000),('hires','New hires',2,1)]):
    y=197+i*72
    plan[key]=value(v)
    plan[key+'_label']=title(name,65,y)
    plan[key+'_read']=title(ref(key),270,y,20,C)
    plan[key+'_less']=title('−',380,y,22,W,action=['set',key,['max',0,['-',ref(key),step]]])
    plan[key+'_more']=title('+',431,y,22,W,action=add(key,step))
plan['net']=value(['-',ref('sales'),['+',ref('cost'),['*',6000,ref('hires')]]])
plan['result']=title('Monthly surplus',515,195,18,G)
plan['amount']=title(['cat','$ ',ref('net')],515,240,38,C)
plan['bar']=dict(kind='rect',x=515,y=320,w=['min',270,['max',0,['/',ref('net'),200]]],h=8,color=C)
plan['salary']=title('Each hire adds $6,000 / month.',515,353,14,G)
orbit=header('Orbit','Adjust the frequency ratio to reshape the curve.')
orbit['ratio']=value(3)
for i in range(150):
    t=2*math.pi*i/150
    u=2*math.pi*(i+1)/150
    def yy(a):return ['+',293,['*',95,['sin',['*',a,ref('ratio')]]]]
    x=460+245*math.cos(t)
    orbit['wave'+str(i)]=line(x,yy(t),460+245*math.cos(u)-x,['-',yy(u),yy(t)],V,2)
orbit['change']=title(['cat','Frequency ×',ref('ratio'),'   ↻'],64,421,18,C,action=['set','ratio',['if',['eq',ref('ratio'),7],1,['+',ref('ratio'),1]]])
studio=header('Studio','Select a checkpoint to change its status.')
for i,name in enumerate(['Define the question','Run the experiment','Review the evidence']):
    key='step'+str(i)
    studio[key]=value(0)
    studio[key+'_label']=title(['cat',['if',ref(key),'●   ','○   '],name],70,191+i*61,21,W,action=['set',key,['-',1,ref(key)]])
studio['summary']=title(['cat',['+',ref('step0'),['+',ref('step1'),ref('step2')]],' / 3 complete'],540,234,25,C)
world=dict(version=1,spaces=dict(origin=home,plan=plan,orbit=orbit,studio=studio),library={})
if __name__=='__main__':
    Path(__file__).with_name('initial.json').write_text(json.dumps(world,separators=(',',':'))+'\n')
