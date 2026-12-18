//! Per-space local sources. Linking, editing, exporting and sending are independent actions.
use super::*;
use medium_store::records::{AppRule,AppChange};
#[path="outcomes.rs"] mod outcomes;
#[path="decision_memory.rs"] mod decision_memory;
#[path="attention.rs"] mod attention;
pub(super) use attention::Attention;
#[path="overview.rs"] mod overview;
#[path="deadlines.rs"] mod deadlines;
#[path="watched_sales.rs"] mod watched_sales;
#[path="agent_files.rs"] mod agent_files;
#[path="intelligence.rs"] mod intelligence;
use medium_store::links::{Link,stamp};
use std::{path::Path,io::Write,sync::mpsc::{self,Receiver}};
use std::os::unix::fs::{OpenOptionsExt,DirBuilderExt};

#[derive(Clone)]
pub(super) enum Action {
    Insight(intelligence::Command),
    Tree(agent_files::Command),
    Open,Close,Add,Page(i32),Preview(usize),Attach(usize),Edit(usize),
    CreateTrialApp,PreviewLabel,CancelLabel,ApplyLabel,ShowTrialApp,
    TrialPage(usize),TrialDays(u8),ApproveTrial,TrialBack,ChangeTrial(&'static str),Acknowledge,
    Outcomes(usize),OutcomesBack,Trial(usize),
    Memory(usize),MemoryBack,ClearMemory(bool),
    Resolve(String),ResolutionBack,ResolutionFocus(usize),ResolutionEdit,ResolutionPreview,ResolutionSave,
    Finding(usize),Dismiss(String),PrepareFinding(String),
    Overview(usize),SelectSource(String),Window(u8),Alerts(usize),Center(usize),History(i32),Forget(bool),Resume,RuleOpen,RuleBack,RuleOn,RuleOff,SetupCompany,Example(&'static str),
    SalesReview,KeepLive,StopLive,Watch(usize),Export(usize),Unlink(usize),Pair(usize,usize,String),Caret,Save,Cancel,
}

struct Center{rules:Vec<J>,index:usize,page:usize,confirm:bool,waiting:bool}

struct Resolution{
    item:attention::Finding, sources:Vec<String>,at:i64,
    fields:Vec<(&'static str,&'static str,String)>,focus:usize,caret:usize,all:bool,
    plan:Option<J>,saved:bool,
}
impl Resolution{
    fn current(&self,watches:&[Watch])->bool{
        self.sources.len()==watches.len() && self.sources.iter().zip(watches).all(|(id,w)|
            !w.last.is_empty() && *id==w.review_key() && stamp(&w.path)==w.last)
    }
}

struct Draft {
    owner:Option<(String,String)>,setup:bool,text:String,caret:usize,all:bool,message:String,
}

struct Editor {
    source:PathBuf, text:String, original:String, prompt:prompt::Prompt, all:bool,
}

enum Change { Edited(PathBuf,String), Exported(PathBuf), Updated(Vec<(PathBuf,String)>), Failed(String) }

#[derive(Default)]
pub(super) struct Book {
    pub open:bool,
    memory:decision_memory::Memory,
    overview:Option<(usize,overview::Report)>,
    finding:Option<usize>,
    resolution:Option<Resolution>,
    alert_page:Option<usize>,
    center:Option<Center>,
    draft:Option<Draft>,
    review:Option<intelligence::Review>,
    tree:Option<agent_files::Browser>,
    space:String,
    list:Vec<Link>,
    stamps:HashMap<PathBuf,String>,
    page:usize,
    checked:Option<Instant>,
    task:Option<Receiver<Change>>,
    editor:Option<Editor>,
    message:String,
    scroll:f64,
}

fn base(path:&Path)->String{
    path.file_name().unwrap_or_default().to_string_lossy().replace(['\n','\r','\t']," ")
}

fn editable(path:&Path)->bool{
    matches!(path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase().as_str(),
        "txt"|"md"|"markdown"|"csv"|"tsv"|"json"|"yaml"|"yml"|"xml"|"toml")
}

fn suggestion(list:&[Link])->Option<(usize,usize,String)>{
    // A common label suggests a possible key. Verify actual records before joining.
    let norm=|s:&str|s.to_lowercase().chars().filter(|c|c.is_alphanumeric()).collect::<String>();
    let mut seen=HashMap::new();
    for (i,l) in list.iter().enumerate(){
        for col in &l.columns{
            let key=norm(col);
            if !((key.ends_with("id") && key.len()>3 && key!="paid") ||
                matches!(key.as_str(),"email"|"invoice"|"order"|"sku"|"client"|"customer"|"productcode"|"cnpj"|"cliente"|"pedido")){continue}
            if let Some(&j)=seen.get(&key){
                if j!=i{return Some((j,i,col.clone()))}
            }
            seen.insert(key,i);
        }
    }
    None
}

// Never write through a source path. A unique directory also preserves the
// original extension for apps that import by file type.
fn copy_file(root:&Path,path:&Path,body:Option<&str>)->std::io::Result<PathBuf>{
    let stem:String=path.file_stem().unwrap_or_default().to_string_lossy().chars().take(45).collect();
    let ext=path.extension().map_or(String::new(),|s|format!(".{}",s.to_string_lossy()));
    let label=if body.is_some(){"v"}else{"copy"};
    fs_private(root)?;
    let mut n=if body.is_some(){2}else{1};
    loop{
        let to=root.join(format!("{stem} {label}{n}{ext}"));
        let mut file=match std::fs::File::options().create_new(true).write(true).mode(0o600).open(&to){
            Ok(f)=>f,Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists && n<1000=>{n+=1;continue}
            Err(e)=>return Err(e),
        };
        let result=(||{
            if let Some(text)=body{file.write_all(text.as_bytes())?;}
            else{
                use std::io::Read;
                let src=std::fs::File::open(path)?;
                let meta=src.metadata()?;
                if !meta.is_file() || meta.len()>32*1024*1024{return Err(std::io::Error::other("File exceeds the export limit."))}
                let bytes=std::io::copy(&mut src.take(meta.len()),&mut file)?;
                if bytes!=meta.len(){return Err(std::io::Error::other("The source changed during export."))}
            }
            file.sync_all()
        })();
        if let Err(e)=result{let _=std::fs::remove_file(&to);return Err(e)}
        return Ok(to)
    }
}
fn fs_private(dir:&Path)->std::io::Result<()>{
    std::fs::DirBuilder::new().mode(0o700).recursive(true).create(dir)
}

impl Book {
    fn task(&mut self,job:impl FnOnce()->Change+Send+'static){
        let (tx,rx)=mpsc::sync_channel(1);
        self.task=Some(rx);
        let _=std::thread::Builder::new().name("workspace-files".into()).spawn(move||{let _=tx.send(job());});
    }
    pub fn scroll(&mut self,dy:f64){
        if let Some(t)=&mut self.tree{
            self.scroll+=dy;
            if self.scroll.abs()>90.{t.turn(if self.scroll>0.{-1}else{1});self.scroll=0.;}
            return
        }
        if let Some(r)=&mut self.review{
            self.scroll+=dy;
            if self.scroll.abs()>90.{r.turn(if self.scroll>0.{-1}else{1});self.scroll=0.;}
            return
        }
        if let Some(editor)=self.editor.as_mut(){editor.prompt.scroll(dy);return}
        self.scroll+=dy;
        if self.scroll.abs()>90.{
            self.page=self.page.saturating_add_signed(if self.scroll>0.{-1}else{1}).min(self.list.len().saturating_sub(1)/5);
            self.scroll=0.;
        }
    }
    fn reload(&mut self,store:&Store){
        match store.links(&self.space){
            Ok(v)=>self.list=v,
            Err(_)=>self.message="Cannot read workspace links.".into(),
        }
        self.checked=None;
        self.page=self.page.min(self.list.len().saturating_sub(1)/5);
    }
    pub fn poll(&mut self)->bool{
        if !self.open{self.review=None;self.tree=None;}
        if let Some(t)=self.tree.as_mut(){return t.poll()}
        if let Some(r)=self.review.as_mut(){return r.poll()}
        let mut changed=false;
        if let Some(task)=&self.task{
            let event=match task.try_recv(){
                Ok(v)=>v,Err(mpsc::TryRecvError::Empty)=>return false,
                Err(_)=>Change::Failed("File task interrupted.".into()),
            };
            self.task=None;
            changed=true;
            match event{
                Change::Edited(source,text)=>{
                    self.editor=Some(Editor{source,original:text.clone(),text,prompt:Default::default(),all:false});
                    self.message.clear();
                }
                Change::Exported(to)=>{
                    self.message=format!("Exported {}",base(&to));
                    #[cfg(not(test))]
                    if let Ok(mut c)=std::process::Command::new("/usr/bin/open").arg("-R").arg(to).spawn(){
                        std::thread::spawn(move||{let _=c.wait();});
                    }
                }
                Change::Updated(stamps)=>self.stamps=stamps.into_iter().collect(),
                Change::Failed(message)=>self.message=message,
            }
        }
        if self.open && self.editor.is_none() && !self.list.is_empty() && self.checked.is_none_or(|t|t.elapsed()>Duration::from_secs(3)){
            self.checked=Some(Instant::now());
            let paths:Vec<_>=self.list.iter().skip(self.page*5).take(5).map(|l|l.path.clone()).collect();
            self.task(move||Change::Updated(paths.into_iter().map(|p|{let s=stamp(&p);(p,s)}).collect()));
        }
        changed
    }
}

impl App {
    pub(super) fn current_links(&self)->Vec<Link>{
        self.attached.iter().filter_map(|p|{
            let v=self.files.loaded.get(p)?;
            if v.error{return None}
            Some(Link{path:p.clone(),stamp:v.stamp.clone(),summary:v.info.clone(),
                columns:v.rows.first().cloned().unwrap_or_default()})
        }).collect()
    }

    pub(super) fn open_book(&mut self){
        self.menu=None;
        self.book.overview=None;self.book.finding=None;self.book.resolution=None;
        if let Some(index)=self.watches.iter().position(|w|w.space==self.space){
            self.watches.swap(0,index);
        }
        self.files.preview=false;
        if self.book.space!=self.space{
            self.book=Book{space:self.space.clone(),..Default::default()};
        }
        self.book.memory=Default::default();
        self.book.memory.refresh(&self.store);
        self.book.review=None;
        self.book.tree=None;
        self.book.draft=None;self.book.center=None;self.book.alert_page=None;
        self.book.message.clear();
        self.book.page=0;
        self.book.open=true;
        self.book.reload(&self.store);
    }

    pub(super) fn book_key(&mut self,key:&Key,text:Option<&str>){
        let cmd=self.mods.super_key()||self.mods.control_key();
        if self.book.memory.trial_page.is_some(){
            if matches!(key,Key::Named(NamedKey::Escape)){
                self.book_action(if self.book.memory.label_preview.is_some(){Action::CancelLabel}else{Action::TrialBack});
            }
            return
        }
        if self.book.memory.outcome_page.is_some(){
            if matches!(key,Key::Named(NamedKey::Escape)){self.book_action(Action::OutcomesBack);}
            return
        }
        if self.book.memory.page.is_some(){
            if matches!(key,Key::Named(NamedKey::Escape)){self.book_action(Action::MemoryBack);}
            return
        }
        if let Some(dialog)=&mut self.book.resolution{
            if matches!(key,Key::Named(NamedKey::Escape)){self.book_action(Action::ResolutionBack);return}
            if dialog.plan.is_some() || dialog.fields.is_empty(){return}
            if matches!(key,Key::Named(NamedKey::Tab|NamedKey::Enter)){
                dialog.focus=(dialog.focus+1)%dialog.fields.len();dialog.caret=usize::MAX;dialog.all=false;return
            }
            let v=&mut dialog.fields[dialog.focus].2;
            let old=v.clone();
            edit_keys(v,&mut dialog.caret,&mut dialog.all,key,text,cmd,self.mods.alt_key(),self.mods.shift_key(),false);
            if v.chars().count()>64 || v.chars().any(char::is_control){*v=old;dialog.caret=usize::MAX;}
            return
        }
        if self.book.overview.is_some(){
            if matches!(key,Key::Named(NamedKey::Escape)) && self.book.finding.take().is_none(){self.book.overview=None;}
            return
        }
        if self.book.alert_page.is_some() || (self.book.draft.is_some() && self.watches.first().is_some_and(|w|w.dates.is_some())){
            if matches!(key,Key::Named(NamedKey::Escape)){self.book_action(Action::RuleBack);}
            return
        }
        if self.book.center.is_some(){
            if matches!(key,Key::Named(NamedKey::Escape)){self.book.center=None;}
            return
        }
        if let Some(d)=&mut self.book.draft{
            if matches!(key,Key::Named(NamedKey::Escape)){self.book.draft=None;return}
            let old=d.text.clone();
            edit_keys(&mut d.text,&mut d.caret,&mut d.all,key,text,cmd,self.mods.alt_key(),self.mods.shift_key(),false);
            if d.text.chars().count()>65 || d.text.chars().any(char::is_control){d.text=old;d.caret=usize::MAX;}
            return
        }
        if let Some(t)=&mut self.book.tree{
            match key{
                Key::Named(NamedKey::Escape) if t.confirm=>t.confirm=false,
                Key::Named(NamedKey::Escape)=>self.book.tree=None,
                Key::Named(NamedKey::PageUp|NamedKey::ArrowLeft)=>t.turn(-1),
                Key::Named(NamedKey::PageDown|NamedKey::ArrowRight)=>t.turn(1),
                _=>{}
            }
            return
        }
        if let Some(r)=&mut self.book.review{
            match key{
                Key::Named(NamedKey::Escape)=>self.insight_action(intelligence::Command::Back),
                Key::Named(NamedKey::PageUp|NamedKey::ArrowLeft)=>r.turn(-1),
                Key::Named(NamedKey::PageDown|NamedKey::ArrowRight)=>r.turn(1),
                _=>{}
            }
            return
        }
        if let Some(e)=&mut self.book.editor{
            if matches!(key,Key::Named(NamedKey::Escape)){self.book_action(Action::Cancel);return}
            if cmd && matches!(key,Key::Character(c) if c=="s"){self.book_action(Action::Save);return}
            if !e.prompt.navigate(key,cmd){
                edit_keys(&mut e.text,&mut e.prompt.caret,&mut e.all,key,text,cmd,self.mods.alt_key(),true,true);
            }
            e.prompt.follow=true;
        }else{
            match key{
                Key::Named(NamedKey::Escape)=>self.book_action(Action::Close),
                Key::Named(NamedKey::PageUp|NamedKey::ArrowLeft)=>self.book_action(Action::Page(-1)),
                Key::Named(NamedKey::PageDown|NamedKey::ArrowRight)=>self.book_action(Action::Page(1)),
                _=>{}
            }
        }
    }

    pub(super) fn book_action(&mut self,a:Action){
        let b=&mut self.book;
        match a{
            Action::Tree(c)=>self.tree_action(c),
            Action::Insight(c)=>self.insight_action(c),
            Action::Open=>self.open_book(),
            Action::Close=>b.open=false,
            Action::Add=>{
                let paths=choose_files("Choose files to preview",true);
                for path in paths{self.stage_file(path);}
                self.files.preview=!self.attached.is_empty() && !self.book.open;
            }
            Action::Page(by)=>{
                b.page=b.page.saturating_add_signed(by as isize).min(b.list.len().saturating_sub(1)/5);
                b.checked=None;
            }
            Action::Caret=>if let Some(e)=&mut b.editor{e.prompt.click(self.mouse,&self.fonts);e.all=false;},
            Action::Cancel=>{b.editor=None;b.message.clear();}
            Action::Save=>{
                let Some(e)=b.editor.as_ref() else{return};
                if e.text==e.original{b.message="Make a change before saving a version.".into();return}
                if e.text.len()>256*1024{b.message="Keep this version under 256 KiB.".into();return}
                if e.source.extension().is_some_and(|s|s.eq_ignore_ascii_case("json")) && serde_json::from_str::<J>(&e.text).is_err(){
                    b.message="Check the JSON syntax before saving.".into();return
                }
                let root=db_path().with_file_name("Versions");
                match copy_file(&root,&e.source,Some(&e.text)){
                    Ok(path)=>{
                        let link=Link{stamp:stamp(&path),path,columns:vec![],summary:"Saved version · Original unchanged".into()};
                        if self.store.link_file(&b.space,&link).is_err(){b.message="Saved in Versions. Could not link file.".into();return}
                        b.editor=None;
                        b.page=0;
                        b.message=format!("Saved {}",base(&link.path));
                        b.reload(&self.store);
                    }
                    Err(e)=>b.message=e.to_string(),
                }
            }
            Action::Alerts(page)=>{b.alert_page=Some(page);}
            Action::CreateTrialApp=>{
                let Some(rule)=AppRule::for_trial(&b.memory.trial) else{return};
                self.ensure_company_app(rule.sales());
                self.book.message=if self.world.spaces.contains_key(rule.space()){
                    format!("{} created. Preview the change before applying it.",rule.title())
                }else{"Could not create the app. Check your permissions.".into()};
            }
            Action::ShowTrialApp=>{
                let Some(rule)=AppRule::for_trial(&b.memory.trial) else{return};
                b.open=false;self.open_company_app(rule.sales());
            }
            Action::PreviewLabel=>{
                if let Some(change)=AppChange::preview(&self.world,&b.memory.trial){
                    b.memory.label_preview=Some((self.rev,b.memory.trial.clone(),change));
                    b.message.clear();
                }
            }
            Action::CancelLabel=>{b.memory.label_preview=None;b.message.clear();}
            Action::ApplyLabel=>{
                let Some((rev,trial,change))=b.memory.label_preview.take() else{return};
                let result=self.store.change_trial_app(rev,&trial,change);
                b.message=match result{
                    Ok(())=>if change.undo{"App change undone.".into()}else{format!("Updated {}.",change.rule.title())},
                    Err(e)=>e.message,
                };
                b.memory.refresh(&self.store);
                self.poll();
            }
            Action::TrialPage(index)=>{
                b.memory.label_preview=None;
                b.memory.refresh(&self.store);
                if b.memory.outcome_page.is_some(){
                    b.memory.trial_page=Some(index);b.memory.days=14;b.message.clear();
                }
            }
            Action::TrialDays(days)=>b.memory.days=days,
            Action::TrialBack=>{b.memory.trial_page=None;b.message.clear();}
            Action::ApproveTrial=>{
                let Some(pattern)=b.memory.trial_page.and_then(|i|b.memory.outcomes.patterns.get(i)) else{return};
                match self.store.start_guided_trial(&pattern.client,&pattern.topic,b.memory.days,&b.memory.rows){
                    Ok(trial)=>{b.memory.trial=trial;b.message="Trial started. Matching actions now have a checklist.".into();}
                    Err(e)=>{b.memory.refresh(&self.store);b.memory.trial_page=None;b.message=e.message;}
                }
            }
            Action::ChangeTrial(action)=>{
                match self.store.change_guided_trial(&b.memory.trial,action){
                    Ok(trial)=>{
                        b.memory.trial=trial;b.message.clear();
                        if action=="remove"{b.memory.trial_page=None;b.message="Checklist removed. Your company records are unchanged.".into();}
                    }
                    Err(e)=>{b.memory.refresh(&self.store);b.message=e.message;}
                }
            }
            Action::Acknowledge=>{
                if let Some(plan)=b.resolution.as_mut().filter(|d|!d.saved).and_then(|d|d.plan.as_mut()){
                    if plan["check"].is_object(){plan["checked"]=json!(plan["checked"]!=true);}
                }
            }
            Action::Outcomes(index)=>{
                b.memory.refresh(&self.store);
                if b.memory.page.is_some(){b.memory.outcome_page=Some(index);}
                b.message.clear();
            }
            Action::OutcomesBack=>{b.memory.outcome_page=None;b.message.clear();}
            Action::Trial(index)=>{
                if !self.attached.is_empty() || self.asking.as_deref().is_some_and(|v|!v.trim().is_empty()){
                    b.message="Finish or clear the existing draft first.".into();return
                }
                if !self.store.decision_history().is_ok_and(|rows|rows==b.memory.rows){
                    b.memory.refresh(&self.store);
                    b.message="History changed. Review the new results first.".into();return
                }
                let Some(trial)=b.memory.outcomes.patterns.get(index) else{return};
                let prompt=trial.prompt();
                b.open=false;b.memory=Default::default();
                self.insert_prompt(&prompt);
            }
            Action::Memory(page)=>{
                match self.store.decision_history(){
                    Ok(rows)=>{
                        b.memory.load(rows);b.memory.outcome_page=None;b.memory.page=Some(page);b.memory.confirm=None;b.message.clear();
                    }
                    Err(e)=>{b.memory=Default::default();b.message=e.message;}
                }
            }
            Action::MemoryBack=>{b.memory.page=None;b.memory.confirm=None;b.message.clear();}
            Action::ClearMemory(confirmed)=>{
                if !confirmed{
                    if b.memory.confirm.take().is_none(){
                        b.memory.confirm=b.memory.rows.first().and_then(|r|r["seq"].as_i64());
                    }
                }else if let Some(through)=b.memory.confirm.take(){
                    b.message=match self.store.clear_decision_history(through){
                        Ok(())=>"History cleared. Company records are unchanged.".into(),
                        Err(e)=>e.message,
                    };
                    b.memory.refresh(&self.store);
                }
            }
            Action::Resolve(key)=>{
                let Some(item)=self.attention.visible().find(|f|f.key()==key).cloned() else{return};
                if self.store.alert_owner().is_err(){b.message="Ask the company owner to review this action.".into();return}
                let board=match self.store.live_board(){Ok(v)=>v,Err(e)=>{b.message=e.message;return}};
                let mut fields=Vec::new();
                if board["company"].is_null(){fields.push(("company","Company name",String::new()));}
                if item.action["action"]=="assign"{
                    fields.push(("owner","Project owner",String::new()));
                    fields.push(("hours","Estimated hours · required only for a new project",String::new()));
                }
                let preview=fields.is_empty();
                b.message.clear();
                b.resolution=Some(Resolution{item,at:board["at"].as_i64().unwrap(),sources:self.watches.iter().map(Watch::review_key).collect(),
                    fields,focus:0,caret:usize::MAX,all:false,plan:None,saved:false});
                if preview{self.book_action(Action::ResolutionPreview);}
            }
            Action::ResolutionFocus(i)=>if let Some(d)=b.resolution.as_mut().filter(|d|i<d.fields.len()){
                d.focus=i;d.caret=usize::MAX;d.all=false;
            }
            Action::ResolutionBack=>{
                if b.resolution.take().is_some_and(|d|d.saved){b.finding=None;}
                b.message.clear();
            }
            Action::ResolutionEdit=>{
                if let Some(d)=b.resolution.as_mut().filter(|d|!d.saved){d.plan=None;b.message.clear();}
            }
            Action::ResolutionPreview|Action::ResolutionSave=>{
                let Some(d)=b.resolution.as_mut().filter(|d|!d.saved) else{return};
                if !d.current(&self.watches) || !self.attention.visible().any(|f|*f==d.item){
                    b.message="Files changed. Go back and check the latest evidence.".into();return
                }
                if matches!(a,Action::ResolutionPreview){
                    let mut input=d.item.action.clone();
                    input["at"]=json!(d.at);
                    for (key,_,v) in &d.fields{
                        input[*key]=if *key=="hours"{json!(v.trim().parse::<u64>().ok())}else{json!(v.trim())};
                    }
                    match self.store.resolution_plan(&input){
                        Ok(plan)=>{d.plan=Some(plan);b.message.clear();}
                        Err(e)=>{if d.fields.is_empty(){b.resolution=None;} b.message=e.message;}
                    }
                }else if let Some(plan)=&d.plan{
                    match self.store.confirm_resolution(plan){
                        Ok(())=>{
                            d.saved=true;
                            b.memory.refresh(&self.store);
                            b.message="Source files are unchanged. No messages were sent.".into();
                            self.reload_records();
                        }
                        Err(e)=>b.message=e.message,
                    }
                }
            }
            Action::Finding(index)=>{
                if b.overview.is_none(){b.overview=Some((0,overview::report(&self.watches)));}
                b.finding=Some(index);b.message.clear();
            }
            Action::Dismiss(key)=>{
                if self.attention.items.iter().any(|f|f.key()==key){self.attention.hidden.insert(key);}
                b.message.clear();
                if self.attention.count()==0{b.finding=None;}
            }
            Action::PrepareFinding(key)=>{
                let Some(f)=self.attention.visible().find(|f|f.key()==key).cloned() else{return};
                if self.watches.iter().any(|w|w.last.is_empty() || stamp(&w.path)!=w.last){
                    b.message="A source changed. Wait for the next refresh and check the evidence.".into();return
                }
                if !self.attached.is_empty() || self.asking.as_deref().is_some_and(|text|!text.trim().is_empty()){
                    b.message="Finish or clear your existing draft first.".into();return
                }
                b.open=false;b.overview=None;b.finding=None;
                self.insert_prompt(&f.prompt());
            }
            Action::Overview(page)=>{
                b.finding=None;
                if let Some((current,_))=&mut b.overview{*current=page;}
                else{b.overview=Some((page,overview::report(&self.watches)));b.message.clear();}
            }
            Action::SelectSource(space)=>{
                if let Some(index)=self.watches.iter().position(|w|w.space==space){
                    self.watches.swap(0,index);
                    b.overview=None;
                    b.message=format!("Selected {} · {}",space,base(&self.watches[0].path));
                }
            }
            Action::Window(days)=>{
                if let (Some(d),Some(t))=(&mut b.draft,self.watches.first().and_then(|w|w.dates.as_ref())){
                    d.text=t.kind.sentence(days);
                }
            }
            Action::Center(index)=>{
                b.message.clear();
                match self.store.local_rules(){
                    Ok(rules)=>{
                        let index=if index==usize::MAX{
                            rules.iter().position(|r|self.watches.first().is_some_and(|w|w.matches(r))).unwrap_or(0)
                        }else{index.min(rules.len().saturating_sub(1))};
                        b.center=Some(Center{rules,index,page:0,confirm:false,waiting:false});
                    }
                    Err(_)=>b.message="Only the owner can manage saved rules.".into()
                }
            }
            Action::History(by)=>if let Some(c)=&mut b.center{c.page=c.page.saturating_add_signed(by as isize);},
            Action::Forget(confirmed)=>{
                let Some(c)=&mut b.center else{return};
                if !confirmed{c.confirm=!c.confirm;return}
                if !c.confirm{return}
                let Some(rule)=c.rules.get(c.index) else{return};
                if self.watches.iter().any(|w|w.matches(rule) && w.active()){return}
                let index=c.index;
                match self.store.forget_local_rule(rule["id"].as_i64().unwrap()){
                    Ok(())=>self.book_action(Action::Center(index)),
                    Err(e)=>{c.confirm=false;b.message=e.message;}
                }
            }
            Action::Resume=>{
                let Some(c)=&mut b.center else{return};
                let Some(rule)=c.rules.get(c.index) else{return};
                if let Some(index)=self.watches.iter().position(|w|w.matches(rule)){
                    self.watches.swap(0,index);
                    let w=&self.watches[0];
                    if w.active(){return}
                    if !w.ready(){b.message="Wait for the file to finish checking.".into();return}
                    self.book_action(Action::RuleOpen);
                }else{
                    let space=rule["space"].as_str().unwrap().to_owned();
                    let path=PathBuf::from(rule["path"].as_str().unwrap());
                    if !self.store.links(&space).is_ok_and(|links|links.iter().any(|l|l.path==path)){
                        b.message="Source unlinked. Reconnect the file in its original table.".into();return
                    }
                    if let Err(e)=start_watch(&mut self.watches,space,path,true){b.message=e.into();return}
                    c.waiting=true;
                    b.message="Checking the source before review…".into();
                }
            }
            Action::RuleOpen=>{
                b.center=None;
                let Some(w)=self.watches.first() else{return};
                if let Some(t)=&w.dates{
                    let owner=self.store.alert_owner().ok().map(|id|(id,String::new()));
                    let message=if owner.is_none(){"Only the owner can enable alerts."}else{""};
                    let days=self.store.local_rules().unwrap_or_default().iter().find(|r|w.matches(r))
                        .and_then(|r|t.kind.days(r["sentence"].as_str()?)).unwrap_or(7);
                    b.draft=Some(Draft{owner,setup:false,text:t.kind.sentence(days),caret:0,all:false,message:message.into()});
                    return
                }
                let setup=self.store.live_board().is_ok_and(|v|v["owner"]==true && v["ready"]!=true);
                let owner=self.store.sales_rule_owner().ok().filter(|_|!setup);
                let message=if setup{"Set up Company first, then return to Files."}
                    else if owner.is_none(){"Only the company owner can approve this rule."}else{""};
                let text=self.store.local_rules().unwrap_or_default().iter().find(|r|w.matches(r))
                    .and_then(|r|r["sentence"].as_str()).unwrap_or("Save new open orders at least $1000").to_owned();
                b.draft=Some(Draft{owner,setup,text,
                    caret:usize::MAX,all:false,message:message.into()});
                if let Some(rule)=&w.rule{b.draft.as_mut().unwrap().owner=Some(rule.owner.clone());}
            }
            Action::RuleBack=>{b.overview=None;b.alert_page=None;b.draft=None;b.center=None;b.message.clear();},
            Action::SetupCompany=>{
                b.open=false;b.draft=None;
                self.company_action(company::Action::Live("board"));
                self.company_action(company::Action::FlowApp);
            }
            Action::Example(text)=>if let Some(d)=&mut b.draft{d.text=text.into();d.caret=usize::MAX;d.all=false;},
            Action::RuleOff=>{
                let index=b.center.as_ref().map_or(usize::MAX,|c|c.index);
                if let Some(rule)=b.center.as_ref().and_then(|c|c.rules.get(c.index)){
                    if let Some(w)=self.watches.iter_mut().find(|w|w.matches(rule)){w.pause(&self.store,"Paused by owner");}
                }else if let Some(w)=self.watches.first_mut(){w.pause(&self.store,"Paused by owner");}
                b.draft=None;
                self.book_action(Action::Center(index));
                self.book.message="Rule paused. The table still refreshes.".into();
            }
            Action::RuleOn=>{
                let (Some(w),Some(d))=(self.watches.first_mut(),&mut b.draft) else{return};
                if let Some(t)=&mut w.dates{
                    let (Some(owner),Some(days))=(&d.owner,t.kind.days(&d.text)) else{return};
                    if stamp(&w.path)!=w.last || t.active.is_some(){d.message="File changed. Review again.".into();return}
                    let token=match self.store.approve_local_rule(&owner.0,&w.space,&w.path,&d.text){
                        Ok(v)=>v,Err(e)=>{d.message=e.message;return}
                    };
                    t.reset();
                    t.active=Some((owner.0.clone(),token,days));
                    if let Err(e)=t.check(&self.store,true){
                        w.pause(&self.store,&e);d.message=e;return
                    }
                    w.background=true;b.draft=None;b.message="Alerts on until you quit.".into();b.alert_page=Some(0);
                    return
                }
                let (Some(filter),Some(owner))=(watched_sales::Filter::parse(&d.text),d.owner.clone()) else{return};
                if w.active() || stamp(&w.path)!=w.last || self.store.sales_rule_owner().ok()!=Some(owner.clone()){
                    d.message="File or owner changed. Reopen the rule to review.".into();return
                }
                if !w.ready(){return}
                let token=match self.store.approve_local_rule(&owner.0,&w.space,&w.path,d.text.trim()){
                    Ok(t)=>t,Err(e)=>{d.message=e.message;return}
                };
                w.rule=w.sales.enable(filter,owner,token);
                if w.rule.is_none(){d.message="Check the file before enabling this rule.".into();return}
                w.background=true;
                b.draft=None;b.message="Rule on for this file across workspaces until you quit.".into();
            }
            Action::SalesReview=>{
                b.open=false;
                self.company_action(company::Action::Live("watched"));
            }
            Action::StopLive=>{
                if let Some(w)=self.watches.first_mut(){w.pause(&self.store,"Paused · watch stopped");}
                if !self.watches.is_empty(){
                    let stopped=self.watches.remove(0);
                    b.message=format!("Stopped updating {}.",base(&stopped.path));
                    self.refresh_attention();
                }
            }
            Action::KeepLive=>{
                if let Some(w)=self.watches.first_mut().filter(|w|w.space==b.space && w.baseline.is_some()){
                    w.background=true;
                    b.message="You can switch workspaces. Stop updates here or quit Kitsune.".into();
                }
            }
            Action::Watch(i)=>{
                let Some(l)=b.list.get(i) else{return};
                if let Err(e)=start_watch(&mut self.watches,self.space.clone(),l.path.clone(),false){
                    b.message=e.into();
                }else{
                    b.message="Checking that the table matches the file…".into();
                }
            }
            Action::Unlink(i)=>{
                if let Some(l)=b.list.get(i){
                    if self.store.unlink_file(&b.space,&l.path).is_ok(){
                        if let Some(i)=self.watches.iter().position(|w|w.space==b.space && w.path==l.path){
                            self.watches.remove(i).pause(&self.store,"Paused · source unlinked");
                        }
                        b.reload(&self.store);
                        b.message="Link removed. File still on disk.".into();
                        self.refresh_attention();
                    }else{b.message="Could not remove this link.".into();}
                }
            }
            Action::Preview(i)|Action::Attach(i)=>{
                let Some(l)=b.list.get(i) else{return};
                let path=l.path.clone();
                if stamp(&path).is_empty(){b.message="Original missing. Drop its new location to reconnect.".into();return}
                if !self.attached.contains(&path) && self.attached.len()>=8{b.message="Remove an attachment first.".into();return}
                let changed=stamp(&path)!=l.stamp;
                self.files.loaded.remove(&path);
                self.stage_file(path);
                self.files.preview=changed || matches!(a,Action::Preview(_));
            }
            Action::Edit(i)|Action::Export(i)=>{
                let Some(l)=b.list.get(i) else{return};
                if b.task.is_some(){b.message="Checking files. Try again in a moment.".into();return}
                let path=l.path.clone();
                let editing=matches!(a,Action::Edit(_));
                let root=db_path().with_file_name("Exports");
                b.message=if editing{"Opening…"}else{"Exporting…"}.into();
                b.task(move||{
                    use medium_store::scheduler::{Ticket,Kind};
                    let Ok(_slot)=Ticket::acquire(Kind::Preview,||false) else{return Change::Failed("Resources busy. Try again.".into())};
                    if editing{
                        if !editable(&path) || !path.metadata().is_ok_and(|m|m.is_file() && m.len()<=256*1024){
                            return Change::Failed("Editing supports text files up to 256 KiB.".into())
                        }
                        match std::fs::read_to_string(&path){
                            Ok(text)=>Change::Edited(path,text), Err(e)=>Change::Failed(e.to_string()),
                        }
                    }else{
                        match copy_file(&root,&path,None){
                            Ok(to)=>Change::Exported(to),Err(e)=>Change::Failed(e.to_string()),
                        }
                    }
                });
            }
            Action::Pair(i,j,key)=>{
                let (Some(l),Some(r))=(b.list.get(i),b.list.get(j)) else{return};
                let paths=[l.path.clone(),r.path.clone()];
                if self.attached.iter().any(|p|!paths.contains(p)){b.message="Remove unrelated attachments before comparing.".into();return}
                if [l,r].iter().any(|l|l.stamp!=stamp(&l.path)){b.message="Preview and keep the changed files first.".into();return}
                for path in paths{self.stage_file(path);}
                if self.attached.len()==2 && self.asking.as_ref().is_some_and(|s|s.trim().is_empty()){
                    self.insert_prompt(&format!("Check whether “{key}” links these files. Report duplicates and unmatched values before combining any records."));
                }
            }
        }
    }
}

impl App {
    pub(super) fn book_overlay(&mut self,out:&mut Vec<Cmd>){
        if !self.book.open{return}
        let (w,h)=self.size();
        let d=self.dpi().min(w/868.).min(h/590.);
        let (x,y)=((w-828.*d)/2.,(h-550.*d)/2.);
        let rect=|a:f64,b:f64,c:f64,e:f64|Rect::new(x+a*d,y+b*d,x+(a+c)*d,y+(b+e)*d);
        let ink=theme_in(&self.world,&self.space,"ink","#eeeeee");
        let muted=theme_in(&self.world,&self.space,"ink2","#aaaaaa");
        let mut bg=theme_in(&self.world,&self.space,"surface","#162328");bg[3]=255;
        let accent=if self.light{[171,72,8,255]}else{[255,168,94,255]};
        // a click outside the dialog closes it
        let mut hits=vec![(Rect::new(0.,0.,w,h),Press::Book(Action::Close)),(rect(0.,0.,828.,550.),Press::Nothing)];
        let card=|out:&mut Vec<Cmd>,r:Rect,radius:f64,c:Rgba|{
            out.push(shape(RoundedRect::from_rect(r,radius*d).to_path(0.1),Some(Paint::Solid(c)),None));
        };
        self.dialog(out,rect(0.,0.,828.,550.),bg,d);
        if let Some(e)=self.book.editor.as_mut(){
            e.prompt.area=rect(42.,116.,740.,322.);
            e.prompt.layout(&e.text,&self.fonts,14.*d,740.*d,17);
        }
        let label=|out:&mut Vec<Cmd>,a:f64,b:f64,t:&str,size:f64,c:Rgba,width:f64|{
            self.text(out,&self.fitted(t,size*d,width*d),Point::new(x+a*d,y+b*d),size*d,c);
        };
        let mut button=|out:&mut Vec<Cmd>,a:f64,b:f64,width:f64,t:&str,action:Action,primary:bool|{
            let r=rect(a,b,width,31.);
            if matches!(action,Action::Close){
                let r=Rect::new(r.x1-31.*d,r.y0,r.x1,r.y1);
                if r.contains(self.mouse){card(out,r,7.,alpha(ink,0.08));}
                self.icon(out,"x",r.center(),15.*d,alpha(ink,0.7));
                hits.push((r,Press::Book(action)));
                return
            }
            card(out,r,7.,if primary{alpha(ink,if r.contains(self.mouse){0.86}else{1.})}else{alpha(ink,if r.contains(self.mouse){0.12}else{0.055})});
            let fitted=self.fitted(t,13.*d,(width-16.)*d);
            let tw=self.fonts.width(&fitted,13.*d);
            self.text(out,&fitted,Point::new(r.center().x-tw/2.,r.y0+7.*d),13.*d,if primary{bg}else{ink});
            hits.push((r,Press::Book(action)));
        };
        let b=&self.book;
        if let Some(index)=b.memory.trial_page{
            include!("trial_panel.rs");
        }else if let Some(index)=b.memory.outcome_page{
            include!("outcomes_panel.rs");
        }else if let Some(page)=b.memory.page{
            include!("memory_panel.rs");
        }else if let Some(dialog)=&b.resolution{
            let mut hits_input=vec![];
            include!("resolution_panel.rs");
            hits.extend(hits_input);
        }else if let Some((page,r))=&b.overview{
            if let Some(index)=b.finding{
                include!("attention_panel.rs");
            }else{
                include!("overview_panel.rs");
            }
        }else if let Some(center)=&b.center{
            include!("automation_panel.rs");
        }else if let Some((watch,tracker))=self.watches.first().and_then(|w|Some((w,w.dates.as_ref()?)))
            .filter(|_|b.alert_page.is_some() || b.draft.is_some()){
            include!("deadline_panel.rs");
        }else if let (Some(draft),Some(watch))=(&b.draft,self.watches.first()){
            include!("rule_panel.rs");
        }else if let Some(tree)=&b.tree{
            include!("agent_panel.rs");
        }else if let Some(review)=&b.review{
            include!("insight_panel.rs");
        }else if let Some(e)=&b.editor{
            label(out,28.,21.,&base(&e.source),21.,ink,600.);
            label(out,28.,58.,"Edit a copy. Saving keeps the original file unchanged.",14.,muted,720.);
            card(out,rect(28.,99.,772.,360.),9.,alpha(ink,0.045));
            let first=e.prompt.top.floor() as usize;
            let (row,prefix)=e.prompt.cursor();
            for i in first..(first+17).min(e.prompt.count()){
                let yy=116.+18.2*(i-first) as f64;
                let line=e.prompt.line(i);
                if e.all{card(out,rect(41.,yy,742.,18.),0.,alpha(accent,0.13));}
                self.text(out,line,Point::new(x+42.*d,y+yy*d),14.*d,ink);
                if row==i && !e.all{
                    card(out,rect(42.+self.fonts.width(prefix,14.*d)/d,yy,1.4,18.),0.,accent);
                }
            }
            label(out,28.,475.,&format!("Line {} of {}   ·   ⌘S to save",row+1,e.prompt.count()),13.,muted,390.);
            label(out,28.,506.,&b.message,13.,accent,506.);
            button(out,550.,486.,82.,"Cancel",Action::Cancel,false);
            button(out,644.,486.,156.,"Save new version",Action::Save,true);
            hits.push((e.prompt.area,Press::Book(Action::Caret)));
        }else{
            let title=if b.space=="origin"{"Home".to_string()}else{self.dest_name(&b.space)};
            label(out,28.,21.,&format!("Files  /  {title}"),22.,ink,208.);
            if let Some(w)=self.watches.first(){
                let status=if w.baseline.is_none(){"Checking file"}else if w.background{"Live until you quit"}else{"Live in this table"};
                label(out,28.,62.,&format!("{status}  ·  {}",base(&w.path)),14.,accent,264.);
                if !w.background && w.baseline.is_some(){
                    button(out,452.,56.,222.,"Keep live across workspaces",Action::KeepLive,false);
                }
                if w.ready() || w.active(){
                    if !w.active(){button(out,300.,56.,143.,if w.dates.is_some(){"Set alerts"}else{"Automate sales"},Action::RuleOpen,false);}
                }
                button(out,682.,56.,118.,"Stop updates",Action::StopLive,false);
            }else{
                label(out,28.,62.,"Preview a file or attach it to a request.",14.,muted,565.);
                if !b.memory.rows.is_empty(){button(out,637.,58.,163.,"Decision history",Action::Memory(0),false);}
            }
            let empty=b.list.is_empty();
            // one row of actions, ending at the cross; the cross ends where the list under it ends
            button(out,246.,21.,100.,"Agent files",Action::Tree(agent_files::Command::Open(false)),false);
            button(out,354.,21.,108.,"Automations",Action::Center(usize::MAX),self.watches.first().is_some_and(|w|w.background && w.active()));
            button(out,470.,21.,104.,"+  Add files",Action::Add,false);
            button(out,582.,21.,186.,if empty{"Try sample insights"}else{"Understand my company"},Action::Insight(intelligence::Command::Start(empty)),true);
            button(out,737.,21.,74.,"Close",Action::Close,false);
            if b.list.is_empty(){
                card(out,rect(28.,112.,772.,279.),12.,alpha(ink,0.035));
                self.icon(out,"folder",Point::new(x+412.*d,y+184.*d),40.*d,accent);
                let orders=self.watches.first().is_some_and(|w|!w.sales.pending.is_empty());
                for (text,yy,size,col) in if orders{[
                    ("New orders are ready to review",223.,21.,ink),
                    ("Check the customer, amount and stage before adding each deal.",264.,14.,muted),
                    ("Open deals include a follow-up task. Nothing is sent.",290.,14.,muted)
                ]}else if !self.watches.is_empty(){[
                    ("Your files are live",223.,21.,ink),
                    ("Open Company overview to compare tables and select a file.",264.,14.,muted),
                    ("Drop another file here to import a new table.",290.,14.,muted)
                ]}else{[
                    ("Drop a file anywhere to start",223.,21.,ink),
                    ("Choose Keep in Files in the preview, or use the file to build an app.",264.,14.,muted),
                    ("Kitsune links the source without making a second copy.",290.,14.,muted)]}{
                    label(out,414.-self.fonts.width(text,size*d)/d/2.,yy,text,size,col,744.);
                }
            }
            for (i,l) in b.list.iter().enumerate().skip(b.page*5).take(5){
                let yy=95.+63.*(i%5) as f64;
                card(out,rect(28.,yy,772.,1.),0.,alpha(ink,0.1));
                self.icon(out,"file-text",Point::new(x+45.*d,y+(yy+30.)*d),19.*d,muted);
                let watch=self.can_watch(&l.path);
                if watch{
                    let on=self.watches.iter().any(|w|w.space==b.space && w.path==l.path);
                    if on{
                        label(out,300.,yy+22.,"Watching",13.,accent,80.);
                    }else{
                        button(out,295.,yy+15.,83.,"Watch",Action::Watch(i),false);
                    }
                }
                let width=if watch{220.}else{309.};
                label(out,64.,yy+10.,&base(&l.path),15.,ink,width);
                let state=b.stamps.get(&l.path);
                let missing=state.is_some_and(String::is_empty);
                let changed=state.is_some_and(|s|s!=&l.stamp);
                let summary=if missing{"Original missing"}else if changed{"Source changed · Preview to review"}else{&l.summary};
                label(out,64.,yy+34.,summary,12.5,if changed{accent}else{muted},width);
                if !missing{
                    button(out,386.,yy+15.,81.,"Preview",Action::Preview(i),false);
                    button(out,474.,yy+15.,74.,"Attach",Action::Attach(i),true);
                    if editable(&l.path){button(out,555.,yy+15.,63.,"Edit",Action::Edit(i),false);}
                    button(out,625.,yy+15.,79.,"Export",Action::Export(i),false);
                }
                button(out,712.,yy+15.,88.,"Unlink",Action::Unlink(i),false);
            }
            if let Some(t)=self.watches.first().and_then(|w|w.dates.as_ref()).filter(|t|t.active.is_some()){
                card(out,rect(28.,415.,772.,52.),8.,alpha(accent,0.07));
                label(out,40.,431.,&t.summary,14.,accent,530.);
                button(out,600.,425.,186.,"View alerts  →",Action::Alerts(0),true);
            }else if let Some(w)=self.watches.first().filter(|w|!w.sales.pending.is_empty()){
                card(out,rect(28.,415.,772.,52.),8.,alpha(accent,0.07));
                label(out,40.,431.,&w.sales.status,14.,accent,520.);
                button(out,574.,425.,212.,"Review new orders  →",Action::SalesReview,true);
            }else if let Some((i,j,key))=suggestion(&b.list){
                card(out,rect(28.,415.,772.,52.),8.,alpha(accent,0.07));
                label(out,40.,431.,&format!("{} and {} both have “{}”",base(&b.list[i].path),base(&b.list[j].path),key),14.,accent,575.);
                button(out,625.,425.,162.,"Compare files  →",Action::Pair(i,j,key),false);
            }
            let note=if self.watches.first().is_some_and(|w|!w.sales.pending.is_empty() && (b.message.is_empty() || b.message.ends_with("review orders."))){
                "Existing CRM records stay unchanged.".to_string()
            }else if let Some(w)=self.watches.first().filter(|w|b.message.is_empty() && !w.sales.status.is_empty()){
                w.sales.status.clone()
            }else if b.message.is_empty(){format!("{} files   ·   Unlink keeps the original on disk.",b.list.len())}else{b.message.clone()};
            let width=if b.list.len()>5{342.}else{540.};
            let routine=b.message.is_empty() || b.message.starts_with("Watching while") ||
                b.message.starts_with("You can switch") || b.message.starts_with("Refreshed ");
            if let Some(f)=self.attention.visible().next().filter(|_|routine){
                button(out,28.,486.,width,&format!("Review   ·   {}  →",f.title),Action::Finding(0),false);
            }else{label(out,28.,493.,&note,13.,muted,width);}
            if !self.watches.is_empty(){
                let count=self.attention.count();
                let title=if count>0{format!("Company overview · {count}")}else{"Company overview".into()};
                button(out,if b.list.len()>5{383.}else{601.},486.,198.,&title,Action::Overview(0),true);
            }
            if !empty && b.list.len()<=5 && self.watches.is_empty(){button(out,636.,486.,164.,"Try sample insights",Action::Insight(intelligence::Command::Start(true)),false);}
            if b.page>0{button(out,593.,486.,97.,"Previous",Action::Page(-1),false);}
            if (b.page+1)*5<b.list.len(){button(out,707.,486.,93.,"Next",Action::Page(1),false);}
        }
        self.presses=hits;
    }
}

// Source zero owns the open file controls. Background polling never changes that selection.
fn start_watch(watches:&mut Vec<Watch>,space:String,path:PathBuf,background:bool)->Result<(),&'static str>{
    if watches.iter().any(|w|w.space==space || w.path==path){
        return Err("This table or file is already live. Select it in Company overview.")
    }
    if watches.len()>=3{return Err("Three files are live. Stop one from Company overview first.")}
    watches.insert(0,Watch::new(space,path,background));
    Ok(())
}
pub(super) struct Watch {
    dates:Option<deadlines::Tracker>,
    rule:Option<watched_sales::Rule>,
    sales:watched_sales::Sales,
    pub(super) background:bool,
    stop:std::sync::Arc<std::sync::atomic::AtomicBool>,
    path:PathBuf,
    space:String,
    last:String,
    checked:Option<Instant>,
    baseline:Option<ring::digest::Digest>,
    pending:Option<Receiver<Result<Option<(String,medium_store::stream::Sample)>,String>>>,
}

impl Watch{
    fn new(space:String,path:PathBuf,background:bool)->Self{
        Self{dates:None,rule:None,sales:Default::default(),background,stop:Default::default(),path,space,checked:None,last:String::new(),baseline:None,pending:None}
    }
    fn ready(&self)->bool{self.dates.is_some() || self.sales.ready()}
    fn active(&self)->bool{self.rule.is_some() || self.dates.as_ref().is_some_and(|t|t.active.is_some())}
    pub(super) fn invoices(&self)->bool{self.dates.as_ref().is_some_and(|t|t.kind==deadlines::Kind::Invoice)}
    fn matches(&self,r:&J)->bool{r["space"]==self.space && r["path"].as_str()==self.path.to_str()}
    fn pause(&mut self,store:&Store,reason:&str){
        if let Some(t)=&mut self.dates{
            if let Some((_,token,_))=t.active.take(){let _=store.pause_local_rule(&token,reason);}
            t.reset();
        }
        if let Some(rule)=self.rule.take(){let _=store.pause_local_rule(&rule.token,reason);}
    }

    fn review_key(&self)->String{json!([self.space,self.path.to_string_lossy(),self.last]).to_string()}
    pub(super) fn review(&self)->Option<(String,Vec<J>,String)>{
        if let Some(t)=&self.dates{
            if t.active.is_none() || t.pending.is_empty() || stamp(&self.path)!=self.last{return None}
            return Some((self.review_key(),t.pending.clone(),t.summary.clone()))
        }
        if self.sales.pending.is_empty() || stamp(&self.path)!=self.last{return None}
        Some((self.review_key(),self.sales.pending.clone(),self.sales.status.clone()))
    }
    pub(super) fn accepted(&mut self){
        if let Some(t)=&mut self.dates{t.accept();}else{self.sales.accept();}
    }
}

impl Drop for Watch{
    fn drop(&mut self){self.stop.store(true,std::sync::atomic::Ordering::Relaxed);}
}

fn digest(value:&J)->ring::digest::Digest{
    ring::digest::digest(&ring::digest::SHA256,value.to_string().as_bytes())
}

impl App {
    fn can_watch(&self,path:&Path)->bool{
        medium_store::stream::supported(path) && self.world.spaces.get(&self.space)
            .is_some_and(|v|v["data"]["label"]==format!("the rows of {}",base(path)) && v["cols"]["value"].is_array())
    }

    pub(super) fn refresh_decisions(&mut self){
        if self.book.open{self.book.memory.refresh(&self.store);}
    }

    pub(super) fn leave_table(&mut self){
        let count=self.watches.len();
        self.watches.retain(|w|w.background);
        if count!=self.watches.len(){self.refresh_attention();}
    }

    fn refresh_attention(&mut self)->bool{
        let items=overview::dated(&self.watches,&self.attention.day).findings;
        let changed=self.attention.replace(items);
        if changed && self.book.finding.take().is_some(){
            if self.book.resolution.as_ref().is_some_and(|d|!d.saved){self.book.resolution=None;}
            self.book.message="The evidence changed. Review the latest items.".into();
        }
        changed
    }

    pub(super) fn poll_watch(&mut self){
        let count=self.watches.len();
        self.watches.retain(|w|w.background || w.space==self.space);
        if count!=self.watches.len(){self.refresh_attention();}
        if !self.watches.is_empty() && self.attention.checked.is_none_or(|t|t.elapsed()>=Duration::from_secs(60)){
            self.attention.checked=Some(Instant::now());
            if let Ok((today,_))=self.store.alert_window(0){
                if today!=self.attention.day{
                    self.attention.day=today;
                    if self.refresh_attention(){self.redraw();}
                }
            }
        }
        // Complete the single outstanding scan first. Service the oldest due source next.
        let index=self.watches.iter().position(|w|w.pending.is_some()).or_else(||
            self.watches.iter().enumerate().filter(|(_,w)|w.checked.is_none_or(|t|t.elapsed()>=Duration::from_secs(5)))
                .min_by_key(|(_,w)|w.checked).map(|(i,_)|i));
        let Some(i)=index else{return};
        let w=&mut self.watches[i];
        if let Some(rx)=&w.pending{
            let event=match rx.try_recv(){
                Err(mpsc::TryRecvError::Empty)=>return,
                Err(_)=>Err("File reader interrupted.".to_owned()),
                Ok(v)=>v,
            };
            w.pending=None;
            let file=base(&w.path);
            let away=w.space!=self.space;
            let result=match event{
                Ok(None)=>match w.dates.as_mut().map(|t|t.check(&self.store,false)){
                    Some(Ok(Some(message)))=>Ok(message),Some(Err(e))=>Err(e),_=>return
                },
                Ok(Some((s,t)))=>{
                    let mut source=self.watches.remove(i);
                    let result=self.apply_source(&mut source,s,t);
                    self.watches.insert(i,source);
                    result
                },
                Err(e)=>Err(e),
            };
            let msg=match result{
                Ok(m)=>m,
                Err(m)=>{
                    self.watches.remove(i).pause(&self.store,&format!("Stopped · {m}"));
                    if i==0{self.book.draft=None;self.book.alert_page=None;}
                    format!("{file} stopped. {m}")
                },
            };
            let changed=self.refresh_attention();
            let msg=if changed && !self.book.open && !msg.contains("stopped") && msg.starts_with("Refreshed ") && self.attention.count()>0{
                format!("{} to review in Files → Company overview.",self.attention.count())
            }else{msg};
            if let Some((page,report))=&mut self.book.overview{
                *report=overview::report(&self.watches);
                *page=(*page).min(report.clients.len().saturating_sub(1)/5);
            }
            if i!=0{
                if self.book.open && !away{self.book.reload(&self.store);}
                if self.book.open && self.book.overview.is_some(){self.book.message=msg;}
                else{self.say(msg);}
                self.redraw();
                return
            }
            if self.book.open && self.book.center.is_some(){
                let c=self.book.center.as_ref().unwrap();
                let waiting=c.waiting;
                let index=c.index;
                self.book_action(Action::Center(index));
                self.book.message=msg;
                if waiting && self.book.center.as_ref().and_then(|c|c.rules.get(c.index))
                    .is_some_and(|r|self.watches.first().is_some_and(|w|w.matches(r) && w.ready())){
                    self.book_action(Action::RuleOpen);
                }
            }else if self.book.open && !away{
                self.book.reload(&self.store);
                self.book.message=msg;
            }else{self.say(msg)}
            self.redraw();
        }else if w.checked.is_none_or(|t|t.elapsed()>Duration::from_secs(5)){
            w.checked=Some(Instant::now());
            let path=w.path.clone();
            let last=w.last.clone();
            let stop=w.stop.clone();
            let (tx,rx)=mpsc::sync_channel(1);
            w.pending=Some(rx);
            let _=std::thread::Builder::new().name("table-refresh".into()).spawn(move||{
                let before=stamp(&path);
                let result=if before.is_empty(){
                    Err("File unavailable. Check its location.".to_string())
                }else if before==last{
                    Ok(None)
                }else{
                    medium_store::stream::scan(&path,||stop.load(std::sync::atomic::Ordering::Relaxed))
                        .map(|v|Some((before,v)))
                };
                let _=tx.send(result);
            });
        }
    }

    fn apply_source(&mut self,w:&mut Watch,s:String,mut sample:medium_store::stream::Sample)->Result<String,String>{
        if s.is_empty() || s!=stamp(&w.path){return Err("The source moved or changed during the read.".into())}
        let t=&mut sample.table;
        let space=&w.space;
        if !self.store.links(space).map_err(|e|e.to_string())?.iter().any(|l|l.path==w.path){
            return Err("File link removed.".into())
        }
        let nodes=self.world.spaces.get(space).ok_or("Table closed.")?;
        if nodes["data"]["label"]!=format!("the rows of {}",base(&w.path)){
            return Err("The linked table changed.".into())
        }
        let list=|v:Vec<J>|J::Array(std::iter::once(json!("list")).chain(v).collect());
        let cols=list(t.columns.iter().map(|c|json!(c)).collect());
        let types=list(vec![J::Array(std::iter::once(json!("row")).chain(t.numeric.iter().enumerate()
            .map(|(i,n)|json!([format!("c{i}"),if *n{"number"}else{"text"}]))).collect())]);
        if nodes["cols"]["value"]!=cols || nodes["data"]["shape"]!=types{
            return Err("Columns or data types changed. Preview the file first.".into())
        }
        let count=t.rows.len();
        let data=list(std::mem::take(&mut t.rows).into_iter().map(list).collect());
        let previous=&nodes["data"]["value"];
        if w.baseline.is_none() && previous!=&data{
            return Err("The table and file differ. Import a new table to start watching.".into())
        }
        if let Some(expected)=w.baseline{
            if digest(previous).as_ref()!=expected.as_ref(){return Err("The table was edited. Your changes were kept.".into())}
        }
        let first=w.baseline.is_none();
        let link=Link{path:w.path.clone(),stamp:s.clone(),columns:t.columns.clone(),summary:format!("{} rows · {} columns",t.total,t.numeric.len())};
        if !first && previous!=&data{
            let mut ops=vec![json!({"op":"patch","space":space,"id":"data","fields":{"value":data}})];
            let mut sub=nodes["sub"]["text"].clone();
            if let Some(last)=sub.as_array_mut().and_then(|a|a.last_mut()).filter(|v|v.as_str().is_some_and(|t|t.contains(" · from "))){
                let limit=if t.total>count{format!(" (the first {count} of {})",t.total)}else{String::new()};
                *last=json!(format!(" rows{limit} · from {}",base(&w.path)));
                ops.push(json!({"op":"patch","space":space,"id":"sub","fields":{"text":sub}}));
            }
            self.store.commit(&json!({"base":self.rev,"author":HUMAN,"note":"Refreshed linked table","ops":ops}))
                .map_err(|e|e.message)?;
        }
        if first{w.dates=deadlines::Tracker::detect(&sample).map(deadlines::Tracker::new);}
        if let Some(t)=&mut w.dates{
            if let Err(e)=t.load(&sample){
                if t.active.is_some(){return Err(e)}
                w.dates=None;w.sales.status=e;
            }
        }else{w.sales.update(&sample,first);}

        w.baseline=Some(digest(&data));
        w.last=s;
        self.store.link_file(space,&link).map_err(|e|e.to_string())?;
        let mut review=None;
        if let Some(t)=&mut w.dates{
            review=t.check(&self.store,true)?;
            
            if !self.book.open && review.is_some(){review=review.map(|m|format!("{m} · Open Files for alerts."));}
        }
        if let Some(rule)=&mut w.rule{
            let result=if stamp(&w.path)==w.last{w.sales.run(rule,&mut self.store)}else{Err("File changed again.".into())};
            match result{
                Ok(n) if n>0=>{
                    let noun=if n==1{"deal"}else{"deals"};
                    review=Some(format!("Saved {n} new {noun} to Company. No messages sent."));
                }
                Ok(_)=>{},
                Err(e)=>{w.pause(&self.store,&format!("Stopped · {e}"));review=Some(format!("Rule stopped. {e}"));}
            }
        }
        if review.is_none() && !w.sales.pending.is_empty(){
            review=Some(format!("{} · Open Files to review orders.",w.sales.status));
        }
        let file=base(&w.path);
        self.poll();
        if let Some(msg)=review{return Ok(msg)}
        Ok(if first{"Watching while this table is open.".into()}else{format!("Refreshed {count} rows from {file}.")})
    }
}

#[cfg(test)]
pub(super) fn walkthrough(app:&mut App,path:&Path){
    fn tap(app:&mut App,want:fn(&Action)->bool){
        app.overlays(0.);
        let at=app.presses.iter().find_map(|(r,p)|match p{
            Press::Book(a) if want(a)=>Some(r.center()),_=>None,
        }).expect("file control should be visible");
        app.mouse=at;
        app.click(at,false);
    }
    fn wait(app:&mut App){
        let started=Instant::now();
        loop{
            app.poll_watch();
            assert!(app.watches.iter().filter(|w|w.pending.is_some()).count()<=1);
            app.book.poll();
            if app.book.task.is_none() && app.watches.iter().all(|w|w.pending.is_none() && w.checked.is_some()){break}
            assert!(started.elapsed()<Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn picture(app:&mut App,name:&str){
        if let Some(dir)=std::env::var_os("KIT_RENDER_DIR"){
            let mut cmds=vec![];
            app.book_overlay(&mut cmds);
            let png=medium_render::cpu::png(&cmds,Rect::new(206.,105.,1074.,695.),1042,[250,250,248,255]);
            std::fs::write(PathBuf::from(dir).join(format!("{name}.png")),png).unwrap();
        }
    }
    app.asking=None;
    app.clear_files();
    tap(app,|a|matches!(a,Action::Open));
    wait(app);
    assert_eq!(app.book.list.len(),1);
    assert!(app.store.links("origin").unwrap().is_empty());
    tap(app,|a|matches!(a,Action::Watch(0)));
    wait(app);
    assert!(!app.watches.is_empty(),"{}",app.book.message);
    let reopened=Store::open(&db_path(),None).unwrap();
    assert_eq!(reopened.links(&app.space).unwrap()[0].path,path);
    assert!(!reopened.app_file(&app.space).unwrap().to_string().contains(path.to_str().unwrap()));
    drop(reopened);
    let table=app.space.clone();
    app.arrive("origin".into());
    assert!(app.watches.is_empty());
    app.arrive(table.clone());
    app.open_book();
    tap(app,|a|matches!(a,Action::Watch(0)));
    wait(app);
    picture(app,"watch-start");
    tap(app,|a|matches!(a,Action::KeepLive));
    app.arrive("origin".into());
    app.open_book();
    picture(app,"watch-away");
    let original=std::fs::read_to_string(path).unwrap();
    let updated=include_str!("../../../demo/sales-updated.csv").to_string();
    std::fs::write(path,&updated).unwrap();
    app.watches.first_mut().unwrap().checked=None;
    wait(app);
    assert!(!app.watches.is_empty(),"{}",app.book.message);
    assert_eq!(app.space,"origin");
    assert!(app.world.spaces[&table]["data"]["value"].to_string().contains("0012"));
    assert!(app.book.list.is_empty());
    picture(app,"sales-detected");
    let cursor=app.store.record_cursor().unwrap();
    tap(app,|a|matches!(a,Action::SalesReview));
    let mut cmds=vec![];
    app.company_overlay(&mut cmds);
    if let Some(dir)=std::env::var_os("KIT_RENDER_DIR"){
        let png=medium_render::cpu::png(&cmds,Rect::new(258.,140.,1022.,660.),916,[250,250,248,255]);
        std::fs::write(PathBuf::from(dir).join("sales-review.png"),png).unwrap();
    }
    assert!(app.presses.iter().any(|(_,p)|matches!(p,Press::Company(company::Action::FlowSave))));
    assert_eq!(app.store.record_cursor().unwrap(),cursor);
    std::fs::write(path,updated.replace("1800,Proposed","1850,Proposed")).unwrap();
    assert!(app.flow_action(company::Action::FlowSave).is_err());
    assert_eq!(app.store.record_cursor().unwrap(),cursor);
    std::fs::write(path,&updated).unwrap();
    app.company_action(company::Action::Close);
    app.open_book();
    let cancelled=app.watches.first().unwrap().stop.clone();
    app.watches.first_mut().unwrap().checked=None;
    app.poll_watch();
    assert!(app.watches.first().unwrap().pending.is_some());
    tap(app,|a|matches!(a,Action::StopLive));
    assert!(app.watches.is_empty());
    assert!(cancelled.load(std::sync::atomic::Ordering::Relaxed));
    app.arrive(table.clone());
    app.open_book();
    tap(app,|a|matches!(a,Action::Watch(0)));
    wait(app);
    std::fs::write(path,original.replace("4200","4600")).unwrap();
    app.watches.first_mut().unwrap().checked=None;
    wait(app);
    assert!(app.world.spaces[&table]["data"]["value"].to_string().contains("4600"));
    tap(app,|a|matches!(a,Action::RuleOpen));
    picture(app,"rule-setup");
    let before=app.store.record_cursor().unwrap();
    tap(app,|a|matches!(a,Action::RuleOn));
    assert_eq!(app.store.record_cursor().unwrap(),before);
    let extra=format!("{}\n0013,Reed,East,1800,Proposed\n0014,Lime,West,2500,Won\n",original.trim_end());
    std::fs::write(path,&extra).unwrap();
    app.watches.first_mut().unwrap().checked=None;
    wait(app);
    assert_eq!(app.store.record_cursor().unwrap(),before+1,"{}",app.book.message);
    let watch=app.watches.first().unwrap();
    assert_eq!(watch.sales.pending.len(),1);
    assert_eq!(watch.sales.pending[0]["title"],"Order 0014");
    assert_eq!(watch.rule.as_ref().unwrap().saved,1);
    picture(app,"rule-result");
    tap(app,|a|matches!(a,Action::Center(_)));
    picture(app,"automations");
    tap(app,|a|matches!(a,Action::RuleOff));
    picture(app,"automations-paused");
    tap(app,|a|matches!(a,Action::RuleBack));
    assert!(app.watches.first().unwrap().rule.is_none());
    std::fs::write(path,format!("{extra}0015,Pine,West,3000,Proposed\n")).unwrap();
    app.watches.first_mut().unwrap().checked=None;
    wait(app);
    assert!(app.watches.first().unwrap().sales.pending.iter().any(|r|r["title"]=="Order 0015"));
    assert_eq!(app.store.record_cursor().unwrap(),before+1);
    std::fs::write(path,original.replace("4200","4600")).unwrap();
    app.watches.first_mut().unwrap().checked=None;
    wait(app);
    assert_eq!(app.store.record_cursor().unwrap(),before+1);
    tap(app,|a|matches!(a,Action::StopLive));
    tap(app,|a|matches!(a,Action::Center(_)));
    tap(app,|a|matches!(a,Action::Resume));
    wait(app);
    assert!(app.watches.first().unwrap().rule.is_none());
    assert_eq!(app.book.draft.as_ref().unwrap().text,"Save new open orders at least $1000");
    tap(app,|a|matches!(a,Action::RuleOn));
    assert_eq!(app.store.record_cursor().unwrap(),before+1);
    assert_eq!(app.store.local_rules().unwrap().len(),1);
    let clients=path.with_file_name("customers.csv");
    std::fs::write(&clients,"Client,Owner\nNorthstar,Ana\nHarbor,Lee\n").unwrap();
    let note=path.with_file_name("sales notes.md");
    std::fs::write(&note,"Sales review\n\nCheck the status of every proposal.").unwrap();
    for file in [&clients,&note]{
        app.dropped(file.clone());
        let started=Instant::now();
        while !app.files.loaded.contains_key(file){
            assert!(started.elapsed()<Duration::from_secs(5));
            app.files.poll(&app.attached,None);
            std::thread::sleep(Duration::from_millis(10));
        }
        app.file_action(files::Action::Keep);
        assert!(app.attached.is_empty());
    }
    wait(app);
    assert_eq!(app.book.list.len(),3);
    picture(app,"workspace-files");
    use agent_files::Command as T;
    fn loaded_tree(app:&mut App){
        let start=Instant::now();
        while !app.book.poll(){
            assert!(start.elapsed()<Duration::from_secs(6));
            std::thread::sleep(Duration::from_millis(10));
        }
        let tree=app.book.tree.as_ref().unwrap();
        assert!(tree.snapshot.is_some(),"{}",tree.message);
    }
    tap(app,|a|matches!(a,Action::Tree(T::Open(false))));
    loaded_tree(app);
    assert_eq!(app.book.tree.as_ref().unwrap().path,"manifest.json");
    tap(app,|a|matches!(a,Action::Tree(T::Open(true))));
    loaded_tree(app);
    picture(app,"agent-record");
    tap(app,|a|matches!(a,Action::Tree(T::Select(p)) if p=="links/task/T2.json"));
    picture(app,"agent-links");
    tap(app,|a|matches!(a,Action::Tree(T::Select(p)) if p=="records/contact/C2.json"));
    assert_eq!(app.book.tree.as_ref().unwrap().path,"records/contact/C2.json");
    tap(app,|a|matches!(a,Action::Tree(T::Export)));
    assert!(!db_path().with_file_name("Checkouts").exists());
    tap(app,|a|matches!(a,Action::Tree(T::Confirm)));
    loaded_tree(app);
    assert_eq!(std::fs::read_dir(db_path().with_file_name("Checkouts")).unwrap().count(),1);
    tap(app,|a|matches!(a,Action::Tree(T::Close)));
    use intelligence::Command as I;
    fn reviewed(app:&mut App){
        let start=Instant::now();
        while app.book.review.as_ref().unwrap().data.is_none(){
            assert!(start.elapsed()<Duration::from_secs(5));
            app.book.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    tap(app,|a|matches!(a,Action::Insight(I::Start(false))));
    reviewed(app);
    assert!(app.jobs.is_empty());
    assert!(app.book.review.as_ref().unwrap().data.as_ref().unwrap().findings.iter().any(|f|f.title.contains("no customer match")));
    tap(app,|a|matches!(a,Action::Insight(I::Details(0))));
    tap(app,|a|matches!(a,Action::Insight(I::Prepare)));
    assert!(app.jobs.is_empty() && app.asking.as_deref().unwrap().contains("review table"));
    assert_eq!(app.attached.len(),2);
    app.clear_files();
    app.asking=None;
    app.open_book();
    wait(app);
    tap(app,|a|matches!(a,Action::Pair(..)));
    assert_eq!(app.attached.len(),2);
    assert!(app.asking.as_deref().unwrap().contains("Client"));
    app.clear_files();
    app.asking=None;
    app.open_book();
    wait(app);
    tap(app,|a|matches!(a,Action::Edit(0)));
    wait(app);
    app.book_key(&Key::Named(NamedKey::Enter),None);
    app.book_key(&Key::Character("A".into()),Some("Assign each account to a regional owner."));
    picture(app,"workspace-editor");
    tap(app,|a|matches!(a,Action::Save));
    wait(app);
    let version=app.book.list[0].path.clone();
    assert_ne!(version,note);
    assert!(std::fs::read_to_string(&version).unwrap().contains("\nAssign each"));
    assert!(!std::fs::read_to_string(&note).unwrap().contains("Assign"));
    tap(app,|a|matches!(a,Action::Export(0)));
    wait(app);
    assert_eq!(std::fs::read_dir(db_path().with_file_name("Exports")).unwrap().count(),1);
    tap(app,|a|matches!(a,Action::Unlink(0)));
    assert!(version.exists());
    std::fs::write(path,"Different,Headers\n1,2\n").unwrap();
    app.watches.first_mut().unwrap().checked=None;
    wait(app);
    assert!(app.watches.is_empty());
    let rules=app.store.local_rules().unwrap();
    assert!(rules[0]["events"][0][1].as_str().unwrap().starts_with("Stopped"));
    tap(app,|a|matches!(a,Action::Center(_)));
    picture(app,"automations-stopped");
    tap(app,|a|matches!(a,Action::Forget(false)));
    tap(app,|a|matches!(a,Action::Forget(true)));
    assert!(app.store.local_rules().unwrap().is_empty());
    tap(app,|a|matches!(a,Action::RuleBack));
    app.company_insights(true);
    reviewed(app);
    picture(app,"insights");
    tap(app,|a|matches!(a,Action::Insight(I::Details(1))));
    picture(app,"evidence");
    tap(app,|a|matches!(a,Action::Insight(I::Sources)));
    picture(app,"sources");
    tap(app,|a|matches!(a,Action::Insight(I::Save)));
    assert!(app.book.list[0].summary.contains("6 review items"));
    assert!(app.jobs.is_empty());
    assert!(app.world.spaces[&app.space]["data"]["value"].to_string().contains("4600"));
    app.book.open=false;
    app.arrive("origin".into());
    app.clear_files();
    app.asking=None;
    fn import_table(app:&mut App,source:&Path,text:&str){
        std::fs::write(source,text).unwrap();
        app.dropped(source.to_path_buf());
        let started=Instant::now();
        while !app.files.loaded.contains_key(source){
            assert!(started.elapsed()<Duration::from_secs(5));
            app.files.poll(&app.attached,None);
            std::thread::sleep(Duration::from_millis(10));
        }
        app.file_action(files::Action::Open);
        while !app.jobs.is_empty(){
            assert!(started.elapsed()<Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(20));
            app.collect_results();
        }
        app.asking=None;
        app.clear_files();
        app.open_book();
        wait(app);
        tap(app,|a|matches!(a,Action::Watch(0)));
        wait(app);
        tap(app,|a|matches!(a,Action::RuleOpen));
    }
    let invoices=path.with_file_name("invoices.csv");
    import_table(app,&invoices,include_str!("../../../demo/invoices.csv"));
    picture(app,"invoice-setup");
    tap(app,|a|matches!(a,Action::RuleOn));
    let cursor=app.store.record_cursor().unwrap();
    std::fs::write(&invoices,include_str!("../../../demo/invoices-updated.csv")).unwrap();
    app.watches.first_mut().unwrap().checked=None;
    wait(app);
    picture(app,"invoice-alerts");
    assert_eq!(app.watches.first().unwrap().review().unwrap().1.len(),2);
    tap(app,|a|matches!(a,Action::SalesReview));
    let mut cmds=vec![];
    app.company_overlay(&mut cmds);
    if let Some(dir)=std::env::var_os("KIT_RENDER_DIR"){
        let png=medium_render::cpu::png(&cmds,Rect::new(258.,140.,1022.,660.),916,[250,250,248,255]);
        std::fs::write(PathBuf::from(dir).join("invoice-review.png"),png).unwrap();
    }
    assert!(app.presses.iter().any(|(_,p)|matches!(p,Press::Company(company::Action::FlowSave))));
    assert_eq!(app.store.record_cursor().unwrap(),cursor);
    std::fs::write(&invoices,include_str!("../../../demo/invoices.csv")).unwrap();
    assert!(app.flow_action(company::Action::FlowSave).is_err());
    assert_eq!(app.store.record_cursor().unwrap(),cursor);
    app.company_action(company::Action::Close);
    app.watches[0].checked=None;
    wait(app);
    app.book.open=false;
    app.arrive("origin".into());
    app.clear_files();
    app.asking=None;
    let today=app.store.alert_window(0).unwrap().0;
    let projects=path.with_file_name("projects.csv");
    let data=include_str!("../../../demo/projects.csv").replace("2027-02-15",&today);
    import_table(app,&projects,&data);
    tap(app,|a|matches!(a,Action::Window(0)));
    tap(app,|a|matches!(a,Action::RuleOn));
    let tracker=app.watches.first().unwrap().dates.as_ref().unwrap();
    assert_eq!(tracker.summary,"1 due today");
    assert!(tracker.lines[0].contains("Unassigned"));
    picture(app,"project-alerts");
    assert_eq!(app.store.record_cursor().unwrap(),cursor);
    app.book.open=false;
    app.arrive("origin".into());
    app.clear_files();
    app.asking=None;
    let live=path.with_file_name("live-sales.csv");
    import_table(app,&live,include_str!("../../../demo/sales.csv"));
    tap(app,|a|matches!(a,Action::RuleBack));
    tap(app,|a|matches!(a,Action::KeepLive));
    assert_eq!(app.watches.len(),3);
    assert!(start_watch(&mut app.watches,"fourth".into(),path.into(),true).is_err());
    tap(app,|a|matches!(a,Action::Overview(0)));
    picture(app,"company-overview");
    assert!(app.attention.count()>=2);
    tap(app,|a|matches!(a,Action::Finding(0)));
    picture(app,"attention");
    let mut cursor=cursor;
    for kind in ["remind","assign","review"]{
        let position=app.attention.visible().position(|f|f.action["action"]==kind);
        let Some(index)=position else{assert_eq!(kind,"remind");continue};
        app.book_action(Action::Finding(index));
        tap(app,|a|matches!(a,Action::Resolve(_)));
        if kind=="assign"{
            app.book_key(&Key::Character("Ana".into()),Some("Ana"));
            app.book_key(&Key::Named(NamedKey::Tab),None);
            app.book_key(&Key::Character("24".into()),Some("24"));
            tap(app,|a|matches!(a,Action::ResolutionPreview));
        }
        assert!(app.book.resolution.as_ref().is_some_and(|d|d.plan.is_some()),"{} · {kind}",app.book.message);
        picture(app,&format!("resolution-{kind}"));
        assert_eq!(app.store.record_cursor().unwrap(),cursor);
        tap(app,|a|matches!(a,Action::ResolutionSave));
        assert!(app.book.resolution.as_ref().unwrap().saved,"{}",app.book.message);
        cursor+=1;
        assert_eq!(app.store.record_cursor().unwrap(),cursor);
        picture(app,&format!("verified-{kind}"));
        tap(app,|a|matches!(a,Action::ResolutionBack));
        assert!(app.jobs.is_empty());
    }
    tap(app,|a|matches!(a,Action::Memory(0)));
    assert!(app.book.memory.rows.len()>=2);
    picture(app,"decisions");
    tap(app,|a|matches!(a,Action::ClearMemory(false)));
    tap(app,|a|matches!(a,Action::ClearMemory(false)));
    assert!(app.store.decision_history().unwrap().len()>=2);
    tap(app,|a|matches!(a,Action::MemoryBack));
    tap(app,|a|matches!(a,Action::Finding(0)));
    picture(app,"decision-hint");
    let count=app.attention.count();
    tap(app,|a|matches!(a,Action::Dismiss(_)));
    assert_eq!(app.attention.count(),count-1);
    app.asking=Some("My draft".into());
    tap(app,|a|matches!(a,Action::PrepareFinding(_)));
    assert_eq!(app.asking.as_deref(),Some("My draft"));
    app.asking=None;
    tap(app,|a|matches!(a,Action::PrepareFinding(_)));
    assert!(app.asking.as_ref().unwrap().contains("internal checklist"));
    assert!(app.attached.is_empty() && app.jobs.is_empty());
    assert_eq!(app.store.record_cursor().unwrap(),cursor);
    app.asking=None;
    app.open_book();
    tap(app,|a|matches!(a,Action::Overview(0)));
    assert_eq!(overview::report(&app.watches).linked,4);
    tap(app,|a|matches!(a,Action::Overview(1)));
    tap(app,|a|matches!(a,Action::SelectSource(_)));
    let selected=app.watches[0].space.clone();
    tap(app,|a|matches!(a,Action::Overview(0)));
    tap(app,|a|matches!(a,Action::Finding(0)));
    std::fs::write(&invoices,include_str!("../../../demo/invoices-updated.csv")).unwrap();
    std::fs::write(&live,include_str!("../../../demo/sales-updated.csv")).unwrap();
    std::fs::write(&projects,"Changed,Layout\n1,2\n").unwrap();
    tap(app,|a|matches!(a,Action::PrepareFinding(_)));
    assert!(app.asking.is_none());
    for w in &mut app.watches{w.checked=None}
    wait(app);
    assert!(app.book.finding.is_none());
    assert_eq!(app.watches.len(),2);
    assert_eq!(app.watches[0].space,selected);
    let r=overview::report(&app.watches);
    assert_eq!((r.won,r.unpaid,r.checks),(Some(2614000),Some(500000),1));
    let cached=&app.book.overview.as_ref().unwrap().1;
    assert_eq!((cached.won,cached.unpaid,cached.checks),(r.won,r.unpaid,r.checks));
    assert!(cached.projects.is_none());
    assert_eq!(app.store.record_cursor().unwrap(),cursor);
    tap(app,|a|matches!(a,Action::Finding(0)));
    tap(app,|a|matches!(a,Action::Resolve(_)));
    assert!(app.book.resolution.as_ref().is_some_and(|d|d.plan.is_some()),"{}",app.book.message);
    std::fs::write(&invoices,include_str!("../../../demo/invoices.csv")).unwrap();
    tap(app,|a|matches!(a,Action::ResolutionSave));
    assert!(app.book.message.contains("Files changed"));
    assert_eq!(app.store.record_cursor().unwrap(),cursor);
    if app.attention.day.as_str()>"2026-12-05"{
        tap(app,|a|matches!(a,Action::ResolutionBack));
        std::fs::write(&invoices,include_str!("../../../demo/invoices-repeat.csv")).unwrap();
        std::fs::write(&live,include_str!("../../../demo/sales-repeat.csv")).unwrap();
        for w in &mut app.watches{w.checked=None}
        wait(app);
        let i=app.attention.visible().position(|f|f.action["title"]=="INV-106").unwrap();
        app.book_action(Action::Finding(i));
        let f=app.attention.visible().nth(i).unwrap();
        assert!(app.book.memory.hint(f).unwrap().contains("INV-102"));
        picture(app,"repeat-case");
        tap(app,|a|matches!(a,Action::Resolve(_)));
        tap(app,|a|matches!(a,Action::ResolutionSave));
        tap(app,|a|matches!(a,Action::ResolutionBack));
        let board=app.store.live_board().unwrap();
        let first=board["invoices"].as_array().unwrap().iter().find(|r|r["title"]=="INV-102").unwrap();
        let pay=app.store.live_plan(&json!({"at":board["at"],"step":"pay","id":first["id"]})).unwrap();
        app.store.record_write(&pay["request"],false).unwrap();
        cursor+=2;
        tap(app,|a|matches!(a,Action::Memory(0)));
        tap(app,|a|matches!(a,Action::Outcomes(0)));
        let metric=&app.book.memory.outcomes.metrics[0];
        assert_eq!((metric.cases,metric.observed),(2,1));
        picture(app,"outcomes");
        tap(app,|a|matches!(a,Action::TrialPage(0)));
        tap(app,|a|matches!(a,Action::TrialDays(7)));
        picture(app,"trial-preview");
        tap(app,|a|matches!(a,Action::ApproveTrial));
        assert_eq!(app.book.memory.trial["state"],"active","{}",app.book.message);
        picture(app,"trial-started");
        tap(app,|a|matches!(a,Action::TrialBack));
        app.asking=Some("Keep this draft".into());
        tap(app,|a|matches!(a,Action::Trial(0)));
        assert_eq!(app.asking.as_deref(),Some("Keep this draft"));
        app.asking=None;
        tap(app,|a|matches!(a,Action::Trial(0)));
        assert!(app.asking.as_deref().unwrap().contains("weekly review"));
        assert!(app.jobs.is_empty() && app.attached.is_empty());
        app.asking=None;
        app.open_book();
        std::fs::write(&invoices,include_str!("../../../demo/invoices-trial.csv")).unwrap();
        std::fs::write(&live,include_str!("../../../demo/sales-trial.csv")).unwrap();
        for w in &mut app.watches{w.checked=None}
        wait(app);
        let i=app.attention.visible().position(|f|f.action["title"]=="INV-107").unwrap();
        app.book_action(Action::Finding(i));
        tap(app,|a|matches!(a,Action::Resolve(_)));
        picture(app,"trial-check");
        assert!(!app.presses.iter().any(|(_,p)|matches!(p,Press::Book(Action::ResolutionSave))));
        assert_eq!(app.store.record_cursor().unwrap(),cursor);
        tap(app,|a|matches!(a,Action::Acknowledge));
        tap(app,|a|matches!(a,Action::ResolutionSave));
        assert!(app.book.resolution.as_ref().unwrap().saved);
        cursor+=1;
        tap(app,|a|matches!(a,Action::ResolutionBack));
        tap(app,|a|matches!(a,Action::Memory(0)));
        tap(app,|a|matches!(a,Action::Outcomes(0)));
        tap(app,|a|matches!(a,Action::TrialPage(_)));
        assert_eq!(app.book.memory.trial["cases"],1);
        tap(app,|a|matches!(a,Action::ChangeTrial("end")));
        picture(app,"trial-results");
        tap(app,|a|matches!(a,Action::ChangeTrial("keep")));
        assert_eq!(app.book.memory.trial["state"],"kept");
        if !app.world.spaces.contains_key("company_invoices"){tap(app,|a|matches!(a,Action::CreateTrialApp));}
        let original=app.world.spaces["company_invoices"]["status"]["text"].clone();
        let before=app.rev;
        tap(app,|a|matches!(a,Action::PreviewLabel));
        picture(app,"invoice-change");
        tap(app,|a|matches!(a,Action::CancelLabel));
        assert_eq!(before,app.rev);
        tap(app,|a|matches!(a,Action::PreviewLabel));
        app.commit(vec![json!({"op":"patch","space":"company_invoices","id":"tip","fields":{"text":"Updated tip"}})]);
        tap(app,|a|matches!(a,Action::ApplyLabel));
        assert_eq!(app.world.spaces["company_invoices"]["status"]["text"],original);
        tap(app,|a|matches!(a,Action::PreviewLabel));
        tap(app,|a|matches!(a,Action::ApplyLabel));
        assert_eq!(AppChange::preview(&app.world,&app.book.memory.trial).map(|p|p.undo),Some(true)) ;
        assert!(app.store.change_guided_trial(&app.book.memory.trial,"remove").is_err());
        tap(app,|a|matches!(a,Action::PreviewLabel));
        tap(app,|a|matches!(a,Action::ApplyLabel));
        assert_eq!(app.world.spaces["company_invoices"]["status"]["text"],original);
        assert_eq!(app.world.spaces["company_invoices"]["tip"]["text"],"Updated tip");
        tap(app,|a|matches!(a,Action::ChangeTrial("remove")));
        // A second checklist targets Sales without touching the invoice app.
        for id in 1..=3{
            if id==3{
                let rows=app.store.decision_history().unwrap();
                app.store.start_guided_trial("Cedar","Billing check",7,&rows).unwrap();
            }
            let mut plan=app.store.resolution_plan(&json!({"action":"review","client":"Cedar","topic":"Billing check",
                "title":format!("Check billing for sale {id}"),"at":cursor})).unwrap();
            if id==3{plan["checked"]=json!(true);}
            app.store.confirm_resolution(&plan).unwrap();
            cursor+=1;
        }
        app.poll();
        app.book.memory.refresh(&app.store);
        tap(app,|a|matches!(a,Action::TrialPage(_)));
        tap(app,|a|matches!(a,Action::ChangeTrial("end")));
        tap(app,|a|matches!(a,Action::ChangeTrial("keep")));
        if !app.world.spaces.contains_key("company_pipeline"){tap(app,|a|matches!(a,Action::CreateTrialApp));}
        tap(app,|a|matches!(a,Action::PreviewLabel));
        picture(app,"sales-change");
        let rev=app.rev;
        tap(app,|a|matches!(a,Action::ApplyLabel));
        assert_eq!(app.rev,rev+1,"{}",app.book.message);
        assert_eq!(app.world.spaces["company_pipeline"]["tip"]["text"][0],"cat");
        assert_eq!(app.world.spaces["company_invoices"]["status"]["text"],original);
        app.commit(vec![json!({"op":"patch","space":"company_pipeline","id":"tip","fields":{"text":"Custom dashboard"}})]);
        tap(app,|a|matches!(a,Action::PreviewLabel));
        tap(app,|a|matches!(a,Action::ApplyLabel));
        assert_eq!(app.world.spaces["company_pipeline"]["status"]["text"],Store::company_status(true));
        assert_eq!(app.world.spaces["company_pipeline"]["tip"]["text"],"Custom dashboard");
        tap(app,|a|matches!(a,Action::ChangeTrial("remove")));
        tap(app,|a|matches!(a,Action::OutcomesBack));
        tap(app,|a|matches!(a,Action::ClearMemory(false)));
        tap(app,|a|matches!(a,Action::ClearMemory(true)));
        assert!(app.store.decision_history().unwrap().is_empty());
        assert_eq!(app.store.record_cursor().unwrap(),cursor);
    }
}
