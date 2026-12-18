"""Native, retained vector projection. Only changed items are repainted."""
from collections import deque
import tkinter as tk
from tkinter import messagebox, simpledialog
from kernel import head, read, project, commit

BG='#101614'
PANEL='#19211e'
TEXT='#e5eee8'
MUTED='#a2b5aa'
MINT='#81e5c3'

class Viewer:
    def __init__(self,root,db,space):
        self.root,self.db,self.space=root,db,space
        self.rev=-1
        self.nodes={}
        self.items={}
        self.rows={}
        self.selected=None
        self.zoom=1
        self.dx=self.dy=0
        self.fit=(0,0)
        self.timer=None
        self.pointer=deque(maxlen=7)
        self.pointer_timer=None
        root.title('Computational Medium · Observatory')
        root.geometry('1080x730')
        root.configure(bg=BG)
        top=tk.Frame(root,bg=PANEL,padx=20,pady=10)
        top.pack(fill='x')
        tk.Label(top,text='◈   Computational Medium',bg=PANEL,fg=TEXT,font=('Helvetica',15,'bold')).pack(side='left')
        self.nav=tk.Menubutton(top,text='Spaces ▾',fg=TEXT,bg=PANEL,relief='flat')
        self.nav.pack(side='right',padx=8)
        self.menu=tk.Menu(self.nav,tearoff=False)
        self.nav.configure(menu=self.menu)
        for label,fn in [('History',self.history),('Inspect',self.inspect),('Fit',self.reset)]:
            tk.Button(top,text=label,command=fn,highlightthickness=0).pack(side='right',padx=4)
        self.status=tk.StringVar()
        tk.Label(root,textvariable=self.status,bg=PANEL,fg=MUTED,padx=20,pady=10,anchor='w',font=('Menlo',11)).pack(side='bottom',fill='x')
        self.canvas=tk.Canvas(root,bg=BG,highlightthickness=0,takefocus=True)
        self.canvas.pack(expand=True,fill='both')
        self.canvas.bind('<Configure>',lambda e:self.paint())
        self.canvas.bind('<Motion>',self.move_pointer)
        self.canvas.bind('<Leave>',lambda e:self.clear_pointer())
        self.canvas.bind('<Button-1>',self.click)
        self.canvas.bind('<B1-Motion>',self.drag)
        self.canvas.bind('<ButtonRelease-1>',self.release)
        self.canvas.bind('<MouseWheel>',self.wheel)
        root.bind('<Tab>',self.advance)
        root.bind('<Return>',lambda e:self.activate(self.selected))
        root.bind('<Escape>',lambda e:self.goto('origin'))
        root.bind('i',lambda e:self.inspect())
        root.bind('e',lambda e:self.edit_value())
        self.refresh()
    def goto(self,s):
        if s not in self.world['spaces']:return
        self.space=s
        self.selected=None
        self.zoom=1
        self.dx=self.dy=0
        self.rows={}
        self.load()
    def reset(self):
        self.zoom=1
        self.dx=self.dy=0
        self.paint(True)
    def refresh(self):
        try:
            if head(self.db)!=self.rev:
                initial=self.rev<0
                self.rev,self.world=read(self.db)
                if self.space not in self.world['spaces']:self.space='origin'
                self.menu.delete(0,'end')
                for s in self.world['spaces']:
                    self.menu.add_command(label=s,command=lambda dest=s:self.goto(dest))
                self.load()
                if not initial:self.trace()
        finally:
            self.root.after(750,self.refresh)
    def load(self):
        self.nodes=project(self.world['spaces'][self.space])
        self.paint()
        self.status.set(f'{self.space}   /   r{self.rev}      ·      Drag to pan    Scroll to zoom    Tab to select    I to inspect')
    def paint(self,force=False):
        c=self.canvas
        width,height=c.winfo_width(),c.winfo_height()
        scale=min(width/900,height/540)*self.zoom
        ox=(width-900*scale)/2+self.dx
        oy=(height-540*scale)/2+self.dy
        frame=(scale,ox,oy,width,height,self.space)
        changed=frame!=self.fit or force
        self.fit=frame
        if changed:
            c.delete('grid')
            for x in range(int(ox)%42,width,42):
                c.create_line(x,0,x,height,fill='#17201c',tags='grid')
            for y in range(int(oy)%42,height,42):
                c.create_line(0,y,width,y,fill='#17201c',tags='grid')
            c.tag_lower('grid')
        for i in list(self.items):
            if i not in self.nodes or self.nodes[i]['kind']=='state':
                c.delete(self.items.pop(i))
        for i,n in self.nodes.items():
            k=n['kind']
            if k=='state':continue
            if not changed and self.rows.get(i)==n and i in self.items:continue
            x=ox+n.get('x',0)*scale
            y=oy+n.get('y',0)*scale
            coords=(x,y,x+n.get('w',0)*scale,y+n.get('h',0)*scale)
            opts={'fill':n.get('color',TEXT)}
            if k=='text':
                coords=(x,y)
                opts.update(text=str(n.get('text','')),anchor='nw',font=('Helvetica',-max(1,round(n.get('size',16)*scale))))
            elif k=='line':opts.update(width=max(1,n.get('width',1)*scale))
            else:opts.update(outline='')
            if i in self.items and self.rows.get(i,{}).get('kind')==k:
                item=self.items[i]
                c.coords(item,*coords)
                c.itemconfigure(item,**opts)
            else:
                if i in self.items:c.delete(self.items[i])
                create={'text':c.create_text,'ellipse':c.create_oval,'rect':c.create_rectangle,'line':c.create_line}[k]
                self.items[i]=create(*coords,**opts,tags=('entity',i))
        self.rows=self.nodes.copy()
        self.highlight()
    def highlight(self):
        c=self.canvas
        c.delete('selection')
        if self.selected in self.items:
            box=c.bbox(self.items[self.selected])
            if box:c.create_rectangle(box[0]-4,box[1]-4,box[2]+4,box[3]+4,outline=MINT,dash=(3,3),tags='selection')
    def trace(self):
        self.canvas.delete('trace')
        author,note=self.db.execute('select author,note from revisions where rev=?',(self.rev,)).fetchone()
        self.status.set(f'r{self.rev}   /   {author}   ·   {note}')
        parts=note.split(', ')[-1].split()
        if len(parts)!=3 or parts[1]!=self.space or parts[2] not in self.items:return
        box=self.canvas.bbox(self.items[parts[2]])
        if not box:return
        x,y=box[:2]
        color='#f4ae70' if author=='human' else MINT
        self.canvas.create_line(x+52,y-30,x+33,y-31,x+13,y-9,x,y,smooth=True,width=2,fill=color,tags='trace')
        self.canvas.create_text(x+57,y-30,text=author,anchor='w',fill=color,font=('Menlo',11),tags='trace')
        if self.timer:self.root.after_cancel(self.timer)
        self.timer=self.root.after(2800,lambda:self.canvas.delete('trace'))
    def clear_pointer(self):
        self.canvas.delete('pointer')
        self.pointer.clear()
    def move_pointer(self,e):
        if self.pointer and abs(e.x-self.pointer[-1][0])+abs(e.y-self.pointer[-1][1])<7:return
        self.pointer.append((e.x,e.y))
        c=self.canvas
        c.delete('pointer')
        if len(self.pointer)>1:
            points=[v for pair in self.pointer for v in pair]
            c.create_line(*points,smooth=True,width=2,fill='#8b6240',tags='pointer')
        x,y=e.x+16,e.y+22
        c.create_rectangle(x,y,x+38,y+18,fill=BG,outline='#bd854f',tags='pointer')
        c.create_text(x+19,y+9,text='you',font=('Menlo',10),fill='#efae70',tags='pointer')
        if self.pointer_timer:self.root.after_cancel(self.pointer_timer)
        self.pointer_timer=self.root.after(650,self.clear_pointer)
    def click(self,e):
        self.canvas.focus_set()
        self.start=(e.x,e.y,self.dx,self.dy)
    def drag(self,e):
        x,y,dx,dy=self.start
        self.dx,self.dy=dx+e.x-x,dy+e.y-y
        self.paint()
    def release(self,e):
        if abs(e.x-self.start[0])+abs(e.y-self.start[1])>4:return
        for item in reversed(self.canvas.find_overlapping(e.x-2,e.y-2,e.x+2,e.y+2)):
            tags=self.canvas.gettags(item)
            if 'entity' in tags:
                self.selected=tags[1]
                self.highlight()
                self.activate(self.selected)
                break
    def wheel(self,e):
        self.zoom=max(.45,min(4,self.zoom*(1.1 if e.delta>0 else 1/1.1)))
        self.paint()
    def advance(self,e):
        keys=[i for i,n in self.nodes.items() if 'action' in n]
        if keys:
            self.selected=keys[(keys.index(self.selected)+1)%len(keys)] if self.selected in keys else keys[0]
            self.highlight()
        return 'break'
    def activate(self,i):
        a=self.nodes.get(i,{}).get('action')
        if not a:return
        if a[0]=='go':self.goto(a[1]);return
        self.change({'op':'activate','space':self.space,'id':i})
    def change(self,op):
        try:
            commit(self.db,dict(base=self.rev,author='human',ops=[op]))
            self.rev,self.world=read(self.db)
            if self.space not in self.world['spaces']:self.space='origin'
            self.menu.delete(0,'end')
            for s in self.world['spaces']:
                self.menu.add_command(label=s,command=lambda dest=s:self.goto(dest))
            self.load()
            self.trace()
        except (ValueError,KeyError) as e:messagebox.showinfo('Change needs review',str(e))
    def edit_value(self):
        obj=self.world['spaces'][self.space].get(self.selected,{})
        key='value' if 'value' in obj else 'text'
        old=obj.get(key)
        if type(old) not in (str,int,float):
            self.status.set('Select a literal text or numeric object to edit. Bound fields can be inspected with I.')
            return
        answer=simpledialog.askstring('Edit '+self.selected,key,initialvalue=str(old),parent=self.root)
        if answer is None:return
        try:
            new=type(old)(answer)
        except ValueError:
            messagebox.showinfo('Edit value','Enter a compatible numeric value.')
            return
        self.change({'op':'patch','space':self.space,'id':self.selected,'fields':{key:new}})
    def inspect(self):
        import json
        if self.selected not in self.nodes:
            self.status.set('Select an object on the field, then choose Inspect.')
            return
        obj=self.world['spaces'][self.space][self.selected]
        messagebox.showinfo(self.space+' / '+self.selected,json.dumps({'definition':obj,'resolved':self.nodes[self.selected]},indent=2))
    def history(self):
        rows=list(self.db.execute('select rev,author,note from revisions order by rev desc'))
        top=tk.Toplevel(self.root)
        top.title('Revision history')
        box=tk.Listbox(top,width=74,height=min(16,len(rows)+2))
        box.pack(fill='both',expand=True)
        for r,a,n in rows:box.insert('end',f'r{r}   {a}   {n}')
        def restore():
            if box.curselection():
                r=rows[box.curselection()[0]][0]
                if messagebox.askyesno('Restore checkpoint',f'Make revision {r} the current world?',parent=top):
                    self.change({'op':'restore','revision':r})
                    top.destroy()
        tk.Button(top,text='Restore selected checkpoint',command=restore).pack()
def launch(db,space):
    root=tk.Tk()
    Viewer(root,db,space)
    root.mainloop()
