//! A drop stages local files. Only explicit user actions start agent work.
use super::*;
use std::sync::atomic::{AtomicBool,Ordering};
use std::sync::mpsc::{self,Receiver};

#[derive(Clone)]
pub(super) enum Action { Gaps, Keep, Last, Preview, Close, Next, Remove, Use, Guide, Open, Original, Page(i32), Columns, Target, Choose(String) }

#[derive(Default)]
pub(super) struct Shelf {
    rules:Vec<(String,String)>,
    pub index:usize,
    pub preview:bool,
    pub destinations:bool,
    pub target:Option<String>,
    pub page:usize,
    lookup:Option<(PathBuf,usize,Receiver<Option<Vec<Vec<String>>>>)>,
    slice:Option<(PathBuf,usize,Vec<Vec<String>>)>,
    pub column:usize,
    pub scroll:f64,
    pub loaded:HashMap<PathBuf,Preview>,
    reading:Option<(PathBuf,Receiver<Preview>,Arc<AtomicBool>)>,
    guide:Option<(PathBuf,intake::Request)>,
    pub parked:Option<company::Desk>,
}

#[derive(Default)]
pub(super) struct Preview {
    gaps:Vec<gaps::Gap>,
    pub info:String,
    pub rows:Vec<Vec<String>>,
    pub text:String,
    pub idea:String,
    pub error:bool,
    pub app:bool,
    pub table:bool,
    pub bytes:u64,
    pub stamp:String,
    index:Option<Arc<medium_store::stream::Index>>,
}

fn name(path:&std::path::Path)->String {
    path.file_name().unwrap_or_default().to_string_lossy().chars().filter(|c|!c.is_control()).take(120).collect()
}

fn read(path:&std::path::Path,cancel:&AtomicBool,rules:&[(String,String)])->Preview{
    let file=name(path);
    let mut p=Preview{stamp:medium_store::links::stamp(path),..Preview::default()};
    if let Ok(m)=path.metadata(){p.bytes=m.len();}
    if medium_store::extra::is_picture(path){
        p.info=format!("Image · {} KB · Open original to inspect",p.bytes.div_ceil(1024));
        p.idea="Build an editable view from the layout and content in this image.".into();
        return p
    }
    let mut sampled=None;
    let mut raw_rows=None;
    let mut full_width=false;
    let mut note=String::new();
    let raw=if medium_store::stream::supported(path){
        medium_store::stream::scan(path,||cancel.load(Ordering::Relaxed)).map(|data|{
            if let Some(sheet)=data.sheet{note=format!(" · Sheet 1 · {sheet}");}
            full_width=data.width<=24;
            if data.width>24{note+=" · First 24 columns";}
            p.index=data.index.map(Arc::new);
            raw_rows=Some(data.raw);
            sampled=Some(data.table);
            (data.excerpt,"table")
        })
    }else{medium_store::extra::extract_cancel(path,||cancel.load(Ordering::Relaxed))};
    let (body,how)=match raw{
        Ok(v) if !v.0.trim().is_empty()=>v,
        other=>{
            p.error=true;
            p.info="No readable text".into();
            p.text=other.err().unwrap_or_else(||"This file is empty.".into());
            p.idea="Check the original or export a searchable PDF, CSV or text file.".into();
            return p
        }
    };
    let count=body.chars().count();
    p.text=body.chars().take(16000).collect();
    let ext=path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    p.app=ext=="json" && serde_json::from_str::<J>(&body).is_ok_and(|d|d["medium_app"].is_number());
    let limited=sampled.is_none() && count>=medium_store::extra::FILE_CHARS;
    if p.app{
        p.info="Kitsune application".into();
        p.idea="Explain the structure of this application and suggest one improvement.".into();
    }else if let Some(t)=sampled.or_else(||medium_store::table::parse(&file,&body)){
        p.table=true;
        let keys=t.columns.join(" ").to_lowercase();
        p.idea=if ["sales","revenue","vendas","receita","amount","invoice","total","valor"].iter().any(|k|keys.contains(k)){
            "Build a sales dashboard. Break down totals and flag missing values."
        }else if keys.contains("deadline") || keys.contains("task") || keys.contains("owner"){
            "Build a project tracker. Highlight overdue work and missing owners."
        }else{"Create a searchable table, show key totals and flag missing values."}.into();
        p.info=format!("{} rows · {} columns",t.total,t.columns.len());
        if t.total>t.rows.len(){p.info+=&format!(" · First {} rows in local import",t.rows.len());}
        if p.index.is_some() && p.bytes>400_000{note+=" · AI text limited to 400k characters";}
        p.info+=&note;
        p.rows.push(t.columns);
        if let Some(raw)=raw_rows{
            p.rows.extend(raw);
            if full_width{p.gaps=gaps::detect(&p.rows,t.total,rules);}
        }
        else{
            for row in t.rows{
                p.rows.push(row.into_iter().map(|v|v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string())).collect());
            }
        }
    }else{
        p.info=format!("{} characters · {how}",count);
        p.idea=if matches!(ext.as_str(),"csv"|"tsv"|"json"){
            "Check this file for inconsistent rows and explain how to repair it."
        }else{"Summarize this document and turn deadlines, owners and decisions into an editable tracker."}.into();
    }
    if limited{p.info=format!("First 400k characters only · {}",p.info);}
    p
}

impl Shelf {
    pub fn reset(&mut self){
        self.guide=None;
        if let Some((_,_,cancel))=&self.reading{cancel.store(true,Ordering::Relaxed);}
        self.loaded.clear();
        self.slice=None;
        self.index=0;
        self.page=0;
        self.column=0;
        self.target=None;
        self.preview=false;
        self.destinations=false;
    }
    pub fn poll(&mut self,files:&[PathBuf],window:Option<&Arc<Window>>)->bool{
        let mut changed=false;
        if let Some((path,page,rx))=&self.lookup{
            match rx.try_recv(){
                Ok(Some(rows))=>{self.slice=Some((path.clone(),*page,rows));self.lookup=None;changed=true;}
                Err(mpsc::TryRecvError::Empty)=>{}
                _=>{self.slice=Some((path.clone(),*page,vec![]));self.lookup=None;changed=true;}
            }
        }
        if self.preview && !self.destinations && self.page>=50 && self.lookup.is_none(){
            if let Some(path)=files.get(self.index){
                let page=self.page;
                if !self.slice.as_ref().is_some_and(|(p,i,_)|p==path && *i==page){
                    if let Some(index)=self.loaded.get(path).and_then(|v|v.index.clone()){
                        let (tx,rx)=mpsc::sync_channel(1);
                        let path=path.clone();
                        self.lookup=Some((path.clone(),page,rx));
                        let _=std::thread::Builder::new().name("csv-page".into()).spawn(move||{
                            let _=tx.send(index.page(&path,page));
                        });
                    }
                }
            }
        }
        if let Some((path,r,cancel))=&self.reading{
            if !files.contains(path){cancel.store(true,Ordering::Relaxed);}
            let got=match r.try_recv(){
                Ok(p)=>Some(p),
                Err(mpsc::TryRecvError::Disconnected)=>Some(Preview{error:true,info:"Preview unavailable".into(),..Default::default()}),
                _=>None
            };
            if let Some(p)=got{
                if !cancel.load(Ordering::Relaxed) && files.contains(path){self.loaded.insert(path.clone(),p);}
                self.reading=None;
                changed=true;
            }
        }
        if self.reading.is_none(){
            if let Some(path)=files.iter().find(|p|!self.loaded.contains_key(*p)).cloned(){
                let (tx,rx)=mpsc::sync_channel(1);
                let window=window.map(Arc::downgrade);
                let cancel=Arc::new(AtomicBool::new(false));
                self.reading=Some((path.clone(),rx,cancel.clone()));
                let rules=self.rules.clone();
                let _=std::thread::Builder::new().name("file-preview".into()).spawn(move ||{
                    let _=tx.send(read(&path,&cancel,&rules));
                    if let Some(window)=window.and_then(|w|w.upgrade()){window.request_redraw();}
                });
            }
        }
        if let Some((path,request))=self.guide.as_mut(){
            if let Some(result)=request.poll(){
                if let Some(p)=self.loaded.get_mut(path){
                    if let Some(idea)=result.ok().and_then(|s|serde_json::from_str::<J>(&s).ok())
                        .and_then(|v|v["suggestion"].as_str().map(str::to_string))
                        .filter(|s|!s.trim().is_empty() && s.chars().count()<=300 && !s.chars().any(char::is_control)){
                        p.idea=idea;
                        p.info=format!("AI suggestion · {}",p.info);
                    }else{p.info="AI unavailable · Showing a local suggestion".into();}
                }
                changed=true;
                self.guide=None;
            }
        }
        changed
    }
}

impl App {
    pub(super) fn turn_page(&mut self,by:i32){
        if self.presses.iter().any(|(_,p)|matches!(p,Press::File(Action::Page(n)) if *n==by)){
            self.file_action(Action::Page(by));
        }
    }
    pub(super) fn destination(&self)->&str{
        self.files.target.as_deref().unwrap_or(&self.space)
    }
    pub(super) fn dest_name(&self,id:&str)->String{
        if id=="origin"{return "New app".into()}
        self.world.spaces.get("origin").and_then(|n|n.get(format!("{id}_name")))
            .and_then(|v|v["text"].as_str()).unwrap_or(id).replace('_'," ")
    }
    pub(super) fn clear_files(&mut self){
        self.attached.clear();
        self.files.reset();
        if self.desk.is_none(){self.desk=self.files.parked.take();}
    }
    pub(super) fn stage_file(&mut self,path:PathBuf){
        self.book.open=false;
        if !path.is_file(){self.say("Choose a file instead of a folder.");return}
        if !path.metadata().is_ok_and(|m|m.len()<=32*1024*1024){self.say("Use a file up to 32 MiB.");return}
        if self.attached.is_empty(){self.files.target=Some(self.space.clone());}
        self.files.rules=self.workflow_summary.rules.clone();
        if let Some(i)=self.attached.iter().position(|p|p==&path){
            self.files.index=i;
            self.files.loaded.remove(&path);
            if let Some((active,_,cancel))=&self.files.reading{
                if active==&path{cancel.store(true,Ordering::Relaxed);}
            }
        }
        else if self.attached.len()<8{self.files.index=self.attached.len();self.attached.push(path);}
        else{self.say("Attach up to eight files at once.");return}
        if self.desk.is_some(){self.files.parked=self.desk.take();}
        self.sug_focus=None;
        self.menu=None;
        self.files.page=0;
        self.files.slice=None;
        self.files.column=0;
        self.files.preview=false;
        self.asking.get_or_insert_with(String::new);
        self.files.poll(&self.attached,self.window.as_ref());
    }
    pub(super) fn files_ready(&mut self)->bool{
        for path in &self.attached{
            let Some(p)=self.files.loaded.get(path) else{self.say("Wait for the file preview, then press Return.");return false};
            if p.error{self.say("Remove the unreadable file or choose another copy.");return false}
            if medium_store::links::stamp(path)!=p.stamp{
                self.files.loaded.remove(path);
                self.files.index=self.attached.iter().position(|v|v==path).unwrap_or(0);
                self.files.slice=None;
                self.files.page=0;
                self.files.destinations=false;
                self.files.preview=true;
                self.say("The file changed. Review the updated preview first.");return false
            }
        }
        if !self.world.spaces.contains_key(self.destination()){self.say("Choose an available destination.");return false}
        true
    }
    pub(super) fn file_action(&mut self,a:Action){
        let Some(path)=self.attached.get(self.files.index).cloned() else{return};
        match a {
            Action::Gaps=>{
                if !self.files_ready(){return}
                let Some(p)=self.files.loaded.get(&path) else{return};
                if p.gaps.is_empty() || self.files.parked.is_some(){return}
                let review=company::GapReview{path,stamp:p.stamp.clone(),options:p.gaps.clone()};
                self.files.preview=false;
                if let Err(e)=self.review_gaps(review){self.say(e.message);}
            }
            Action::Keep=>{
                if !self.files_ready(){return}
                let space=self.space.clone();
                if let Some(link)=self.current_links().into_iter().find(|l|l.path==path){
                    if self.store.link_file(&space,&link).is_ok(){
                        self.files.preview=false;
                        if self.asking.as_deref().is_none_or(|s|s.trim().is_empty()){
                            self.file_action(Action::Remove);
                            if self.attached.is_empty(){self.asking=None;}
                        }
                        self.open_book();
                    }else{self.say("Could not save the link.");}
                }
            }
            Action::Last=>if let Some(idx)=self.files.loaded.get(&path).and_then(|p|p.index.as_ref()){
                self.files.page=idx.total.saturating_sub(1)/8;
            }
            Action::Preview=>{self.files.preview=true;self.files.destinations=false;self.files.page=0;}
            Action::Close=>self.files.preview=false,
            Action::Target=>{self.files.preview=true;self.files.destinations=true;self.files.page=0;}
            Action::Choose(id)=>{self.files.target=Some(id);self.files.preview=false;self.files.destinations=false;}
            Action::Page(by)=>self.files.page=self.files.page.saturating_add_signed(by as isize),
            Action::Columns=>if let Some(cols)=self.files.loaded.get(&path).and_then(|p|p.rows.first()){
                self.files.column=if self.files.column+4>=cols.len(){0}else{self.files.column+4};
            }
            Action::Next=>{self.files.index=(self.files.index+1)%self.attached.len();self.files.page=0;self.files.column=0;}
            Action::Remove=>{
                if self.files.guide.as_ref().is_some_and(|(p,_)|p==&path){self.files.guide=None;}
                self.attached.remove(self.files.index);
                self.files.loaded.remove(&path);
                self.files.preview=false;
                if self.attached.is_empty(){self.clear_files()}else{self.files.index=self.files.index.min(self.attached.len()-1);}
            }
            Action::Use=>{
                if let Some(p)=self.files.loaded.get(&path).filter(|p|!p.error){
                    let mut idea=p.idea.clone();
                    if self.asking.as_deref().is_some_and(|s|!s.is_empty()){idea.insert(0,'\n');}
                    self.prompt.caret=usize::MAX;
                    self.sel_all=false;
                    self.insert_prompt(&idea);
                    self.files.preview=false;
                }
            }
            Action::Guide=>{
                if !self.files_ready(){return}
                let Some(p)=self.files.loaded.get(&path) else{return};
                if self.files.guide.is_some(){return}
                let Some(agent)=self.agent.clone().or_else(medium_store::extra::which_agent) else{self.say("Choose a signed-in agent to analyze this excerpt.");return};
                match intake::Request::file(&agent,&p.text.chars().take(3500).collect::<String>()){
                    Ok(job)=>self.files.guide=Some((path,job)),
                    Err(e)=>self.say(e)
                }
            }
            Action::Original=>{
                if let Ok(child)=std::process::Command::new("/usr/bin/qlmanage").arg("-p").arg(&path)
                    .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn(){
                    std::thread::spawn(move||{let mut child=child;let _=child.wait();});
                }else{self.say("Quick Look is unavailable.");}
            }
            Action::Open=>{
                if !self.files_ready(){return}
                self.files.preview=false;
                self.open_file(path);
            }
        }
    }
}

impl App {
    pub(super) fn file_panel(&self,out:&mut Vec<Cmd>,hits:&mut Vec<(Rect,Press)>,tray:Rect,d:f64,modal:bool){
        let Some(path)=self.attached.get(self.files.index) else{return};
        let p=self.files.loaded.get(path);
        let ink=theme_in(&self.world,&self.space,"ink","#eeeeee");
        let muted=theme_in(&self.world,&self.space,"ink2","#aaaaaa");
        let line=alpha(ink,0.16);
        let mut bg=theme_in(&self.world,&self.space,"surface","#162328");bg[3]=255;
        let (w,h)=self.size();
        let d=if modal{d.min(w/784.).min(h/554.)}else{d};
        let x=if modal{(w-744.*d)/2.}else{tray.x0};
        let y=if modal{(h-514.*d)/2.}else{tray.y0};
        let wide=if modal{744.}else{tray.width()/d};
        let rect=|a:f64,b:f64,c:f64,e:f64|Rect::new(x+a*d,y+b*d,x+(a+c)*d,y+(b+e)*d);
        let label=|out:&mut Vec<Cmd>,a:f64,b:f64,t:&str,size:f64,c:Rgba,width:f64|{
            let t=t.chars().take(200).map(|ch|if ch.is_control(){' '}else{ch}).collect::<String>();
            self.text(out,&self.fitted(&t,size*d,(width*d).max(1.)),Point::new(x+a*d,y+b*d),size*d,c);
        };
        let button=|out:&mut Vec<Cmd>,hits:&mut Vec<(Rect,Press)>,a:f64,b:f64,c:f64,t:&str,action:Action,primary:bool|{
            let r=rect(a,b,c,29.);
            if matches!(action,Action::Close){
                let r=Rect::new(r.x1-29.*d,r.y0,r.x1,r.y1);
                if r.contains(self.mouse){out.push(shape(RoundedRect::from_rect(r,7.*d).to_path(0.1),Some(Paint::Solid(alpha(ink,0.08))),None));}
                self.icon(out,"x",r.center(),15.*d,alpha(ink,0.7));
                hits.push((r,Press::File(action)));
                return
            }
            let fill=if primary{alpha(ink,if r.contains(self.mouse){0.86}else{1.})}else{alpha(ink,if r.contains(self.mouse){0.12}else{0.055})};
            out.push(shape(RoundedRect::from_rect(r,7.*d).to_path(0.1),Some(Paint::Solid(fill)),None));
            // the destination reads from its left edge; every other button is centred
            if matches!(action,Action::Target){label(out,a+10.,b+6.,t,13.,ink,c-15.);}
            else{
                let t=t.chars().take(200).map(|ch|if ch.is_control(){' '}else{ch}).collect::<String>();
                let fitted=self.fitted(&t,13.*d,((c-15.)*d).max(1.));
                let tw=self.fonts.width(&fitted,13.*d);
                self.text(out,&fitted,Point::new(r.center().x-tw/2.,r.y0+6.*d),13.*d,if primary{bg}else{ink});
            }
            hits.push((r,Press::File(action)));
        };
        let many=self.attached.len()>1;
        let file=name(path);
        let info=p.map_or("Reading locally…",|v|v.info.as_str());
        let next=format!("{}/{}  →",self.files.index+1,self.attached.len());
        let guiding=self.files.guide.as_ref().is_some_and(|v|v.0==*path);
        if !modal{
            let end=wide-if many{250.}else{182.};
            label(out,22.,12.,&file,14.,ink,end-24.);
            if many{button(out,hits,end,9.,64.,&next,Action::Next,false);}
            button(out,hits,wide-178.,9.,80.,"Preview",Action::Preview,false);
            button(out,hits,wide-94.,9.,78.,"Remove",Action::Remove,false);
            label(out,22.,34.,info,12.,muted,wide-210.);
            if let Some(p)=p{
                if let Some(g)=p.gaps.first().filter(|_|self.files.parked.is_none()){
                    label(out,22.,58.,&g.summary(),13.,ink,wide-167.);
                    button(out,hits,wide-142.,50.,126.,if g.returning{"Compare  →"}else{"Review gaps  →"},Action::Gaps,true);
                }else{
                label(out,22.,58.,&p.idea,13.,ink,wide-145.);
                if !p.error{button(out,hits,wide-120.,50.,104.,"Use idea  →",Action::Use,false);}}
            }
            out.push(shape(Line::new((x+18.*d,y+88.*d),(tray.x1-18.*d,y+88.*d)).to_path(0.1),None,Some((Paint::Solid(line),d))));
            let target=format!("To   {}   ▾",self.dest_name(self.destination()));
            // in the card's lower row, after the plus and the step back
            button(out,hits,84.,tray.height()/d-36.5,(wide*0.34).min(230.),&target,Action::Target,false);
            return
        }
        hits.clear();
        hits.push((Rect::new(0.,0.,w,h),Press::File(Action::Close)));
        hits.push((rect(0.,0.,744.,514.),Press::Nothing));
        self.dialog(out,rect(0.,0.,744.,514.),bg,d);
        button(out,hits,662.,18.,69.,"Close",Action::Close,false);
        let page=self.files.page;
        let pages;
        if self.files.destinations{
            label(out,24.,20.,"Where should Kitsune use these files?",19.,ink,610.);
            label(out,24.,56.,"Select a destination. Your draft and attachments stay together.",14.,muted,680.);
            let mut spaces=vec!["origin".to_string()];
            spaces.extend(self.world.spaces.keys().filter(|id|**id!="origin" && !id.ends_with("_out")).cloned());
            pages=spaces.len().div_ceil(8);
            for (i,id) in spaces.iter().skip(page*8).take(8).enumerate(){
                button(out,hits,24.,100.+i as f64*43.,696.,&self.dest_name(id),Action::Choose(id.clone()),id==self.destination());
            }
        }else{
            label(out,24.,20.,&file,18.,ink,if many{464.}else{540.});
            label(out,24.,54.,info,13.,muted,686.);
            if many{button(out,hits,501.,18.,70.,&next,Action::Next,false);}
            button(out,hits,579.,18.,115.,"Quick Look",Action::Original,false);
            let Some(p)=p else{return};
            if !p.rows.is_empty(){
                let columns=p.rows[0].len();
                let width=696./columns.min(4).max(1) as f64;
                pages=p.index.as_ref().map_or(p.rows.len()-1,|idx|idx.total).div_ceil(8);
                let slice=if page<50{&p.rows[(1+page*8).min(p.rows.len())..]}
                    else if let Some((_,_,rows))=self.files.slice.as_ref().filter(|(f,n,_)|f==path && *n==page){
                        if rows.is_empty(){label(out,32.,145.,"File changed or unavailable. Reopen it in Files.",14.,muted,650.);}
                        &rows[..]
                    }else{
                        label(out,32.,145.,"Reading rows…",14.,muted,650.);
                        &[]
                    };
                for (i,row) in p.rows.iter().take(1).chain(slice.iter().take(8)).enumerate(){
                    let yy=87.+i as f64*29.;
                    if i%2==0{out.push(shape(rect(24.,yy,696.,29.).to_path(0.1),Some(Paint::Solid(alpha(ink,if i==0{0.09}else{0.035}))),None));}
                    for (j,cell) in row.iter().skip(self.files.column).take(4).enumerate(){
                        label(out,32.+j as f64*width,yy+6.,cell,13.,ink,width-14.);
                    }
                }
                if pages>50 && page+1<pages{button(out,hits,412.,354.,94.,"Last page",Action::Last,false);}
                if columns>4{button(out,hits,550.,354.,170.,"Next columns  →",Action::Columns,false);}
            }else{
                let wrapped=self.fonts.wrap(&p.text,14.*d,Face::SANS,686.*d);
                let lines:Vec<_>=wrapped.split('\n').collect();
                pages=lines.len().div_ceil(13);
                for (i,t) in lines.iter().skip(page*13).take(13).enumerate(){label(out,26.,88.+19.*i as f64,t,14.,ink,690.);}
                label(out,24.,335.,"Text preview up to 16,000 characters. Quick Look opens the original.",12.,muted,690.);
            }
            if let Some(g)=p.gaps.first().filter(|_|self.files.parked.is_none()){
                label(out,24.,396.,&g.summary(),14.,ink,541.);
                button(out,hits,578.,389.,142.,if g.returning{"Compare  →"}else{"Review gaps  →"},Action::Gaps,true);
            }else{label(out,24.,396.,&p.idea,14.,ink,690.);}
            if !p.error{
                if !p.text.is_empty(){
                    label(out,24.,421.,"AI guidance sends up to 3,500 characters to your selected agent.",12.,muted,690.);
                    button(out,hits,24.,460.,145.,if guiding{"Analyzing…"}else{"Ask AI for ideas"},Action::Guide,false);
                }
                if (p.table||p.app) && self.attached.len()==1 && self.asking.as_deref().is_none_or(str::is_empty){
                    button(out,hits,177.,460.,236.,if p.app{"Open Kitsune app"}else{"Import as a new table app"},Action::Open,false);
                }
                button(out,hits,421.,460.,122.,"Keep in Files",Action::Keep,false);
                button(out,hits,551.,460.,169.,"Use idea in prompt",Action::Use,true);
            }
        }
        let yy=if self.files.destinations{460.}else{354.};
        if page>0{button(out,hits,24.,yy,95.,"Previous",Action::Page(-1),false);}
        let at=if page>0{126.}else{24.};
        if page+1<pages{button(out,hits,at,yy,74.,"Next",Action::Page(1),false);}
        if pages>1{label(out,at+if page+1<pages{88.}else{6.},yy+6.,&format!("Page {} of {pages}",page+1),13.,muted,288.);}
    }
}

#[cfg(test)]
pub(super) fn walkthrough(app:&mut App){
    app.desk=None;
    app.arrive("origin".into());
    app.asking=None;
    app.onboard=false;
    app.light=true;
    let path=db_path().with_file_name("sales.csv");
    let csv=std::env::var_os("KIT_FIXTURES").map(|d|std::fs::read_to_string(PathBuf::from(d).join("sales.csv")).unwrap())
        .unwrap_or_else(||include_str!("../../../demo/sales.csv").into());
    std::fs::write(&path,csv).unwrap();
    app.dropped(path.clone());
    assert!(app.asking.is_some() && app.jobs.is_empty());
    let start=Instant::now();
    while !app.files.loaded.contains_key(&path){
        assert!(start.elapsed()<Duration::from_secs(5));
        app.files.poll(&app.attached,None);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.files.loaded[&path].rows[1][0],"0001");
    app.check_layout("file-drop",1280.,800.,1.);
    let tap=|app:&mut App,which:fn(&Action)->bool|{
        let _=app.overlays(0.);
        let at=app.presses.iter().find_map(|(r,p)|match p {Press::File(a) if which(a)=>Some(r.center()),_=>None}).unwrap();
        app.click(at,false);
    };
    tap(app,|a|matches!(a,Action::Target));
    tap(app,|a|matches!(a,Action::Choose(id) if id=="origin"));
    tap(app,|a|matches!(a,Action::Preview));
    assert!(app.files.preview);
    let cmds=app.overlays(0.).0;
    if let Some(dir)=std::env::var_os("KIT_RENDER_DIR"){
        let png=medium_render::cpu::png(&cmds,Rect::new(252.,128.,1028.,672.),1164,[250,250,248,255]);
        std::fs::write(PathBuf::from(dir).join("preview.png"),png).unwrap();
    }
    tap(app,|a|matches!(a,Action::Use));
    assert!(app.asking.as_ref().unwrap().contains("sales dashboard"));
    assert!(app.jobs.is_empty());
    app.asking=Some(String::new());
    if let Some(binary)=std::env::var_os("KIT_TEST_ENGINE"){
        std::os::unix::fs::symlink(binary,medium_store::extra::home().join("medium")).unwrap();
        tap(app,|a|matches!(a,Action::Preview));
        tap(app,|a|matches!(a,Action::Open));
        assert_eq!(app.jobs.len(),1);
        while !app.jobs.is_empty(){
            assert!(start.elapsed()<Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(20));
            app.collect_results();
        }
        assert!(app.suggestions.iter().any(|s|s.space==app.space && s.author=="result"),"{:?}",app.message);
        assert_ne!(app.space,"origin");
        app.check_layout("file-result",1280.,800.,1.);
        assert!(app.presses.iter().any(|(_,p)|matches!(p,Press::SuggestOpen)));
        app.sug_open=Some(app.space.clone());
        app.check_layout("file-result-open",1280.,800.,1.);
        assert!(app.sug_card.is_some());
        app.dropped(path.clone());
        assert_eq!(app.destination(),app.space);
        let note=path.with_extension("txt");
        std::fs::write(&note,"Fictional notes").unwrap();
        app.dropped(note);
        assert_eq!(app.attached.len(),2);
        tap(app,|a|matches!(a,Action::Next));
        assert_eq!(app.files.index,0);
        tap(app,|a|matches!(a,Action::Remove));
        assert_eq!(app.attached.len(),1);
        tap(app,|a|matches!(a,Action::Remove));
        assert!(app.attached.is_empty());
        super::workspace::walkthrough(app,&path);
    }
}

#[test]
fn native_documents(){
    if let Some(dir)=std::env::var_os("KIT_FIXTURES"){
        for file in ["brief.pdf","brief.docx"]{
            let p=read(&PathBuf::from(&dir).join(file),&AtomicBool::new(false),&[]);
            assert!(p.text.contains("Fictional sales brief"),"{}: {}",file,p.info);
        }
    }
}
