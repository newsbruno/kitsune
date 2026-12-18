# Run view projection logic without WindowServer.
from unittest.mock import Mock
from collections import Counter
import json
from viewer import Viewer
from kernel import ROOT,project
view=Viewer.__new__(Viewer)
view.space='origin'
view.nodes=project(json.loads((ROOT/'examples/initial.json').read_text())['spaces']['origin'])
view.rows={}
view.selected=None
view.items={}
view.zoom=1
view.dx=view.dy=0
view.fit=None
view.canvas=c=Mock()
c.winfo_width.return_value=900
c.winfo_height.return_value=540
for name in ['create_line','create_text','create_rectangle','create_oval']:
    getattr(c,name).side_effect=iter(range(1,3000))
view.paint()
assert len(view.items)==len(view.nodes)-1
c.reset_mock()
view.paint()
assert not c.coords.called and not c.itemconfigure.called
view.nodes['title']=dict(view.nodes['title'],text='Changed')
view.paint()
assert c.itemconfigure.call_count==1
print('Initial items, idle paint, and single-item update pass.')
