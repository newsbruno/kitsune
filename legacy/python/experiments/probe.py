"""Small bounded experiment. Run once, single-threaded."""
import json
import sqlite3
import time
from xml.etree.ElementTree import Element, SubElement, tostring

points = {f'p{i}': (i % 64 * 12, i // 64 * 12) for i in range(2048)}
start = time.perf_counter()
svg = Element('svg', viewBox='0 0 768 384')
for key, (x, y) in points.items():
    SubElement(svg, 'circle', id=key, cx=str(x), cy=str(y), r='2')
size = len(tostring(svg))
render = (time.perf_counter() - start)*1000
db = sqlite3.connect(':memory:')
db.execute('create table points (id text primary key, x int, y int)')
db.executemany('insert into points values (?,?,?)', [(k,*v) for k,v in points.items()])
db.execute('create index spatial on points(x,y)')
start = time.perf_counter()
hits = db.execute('select id from points where x between 24 and 96 and y between 24 and 96').fetchall()
query = (time.perf_counter() - start)*1000
print(f'{len(points)} vector entities, SVG {size} bytes, generation {render:.2f}ms, spatial query {len(hits)} hits {query:.2f}ms')
print('Full observation bytes',len(json.dumps(points)), 'one update bytes',len(json.dumps({'p8':[94,1]})))
