//! Read-only browser for the same company projection used by CLI and MCP.
use super::*;
use medium_store::records::Snapshot;

#[derive(Clone)]
pub(crate) enum Command {
    SelectPrev, SelectNext, Open(bool), Close, Select(String), Previous, Next, Up, Copy, Export, Confirm, Cancel,
}

pub(super) struct Browser {
    pub sample:bool,
    pub snapshot:Option<Arc<Snapshot>>,
    pub path:String,
    pub dir:String,
    pub entries:Vec<String>,
    pub page:usize,
    pub blocks:Vec<String>,
    pub block:usize,
    pub related:Option<String>,
    pub confirm:bool,
    pub message:String,
    work:Option<Receiver<Result<Outcome,String>>>,
}

enum Outcome{Read(Snapshot),Saved(PathBuf)}

fn work(job:impl FnOnce()->Result<Outcome,String>+Send+'static)->Receiver<Result<Outcome,String>>{
    let (tx,rx)=mpsc::sync_channel(1);
    let _=std::thread::Builder::new().name("company-files".into()).spawn(move||{
        let result=medium_store::scheduler::Ticket::acquire(medium_store::scheduler::Kind::Preview,||false)
            .map_err(|e|e.to_string()).and_then(|_permit|job());
        let _=tx.send(result);
    });
    rx
}

impl Browser {
    pub fn open(sample:bool)->Self{
        let path=db_path();
        let rx=work(move||{
            let store=if sample{
                let mut temp=Store::memory(None).map_err(|e|e.message)?;
                temp.initialize_studio().map_err(|e|e.message)?;
                temp
            }else{
                if !path.is_file(){return Err("Company database unavailable.".into())}
                Store::open(&path,None).map_err(|e|e.message)?
            };
            store.company_snapshot().map(Outcome::Read).map_err(|e|e.message)
        });
        Self{sample,snapshot:None,path:String::new(),dir:String::new(),entries:vec![],page:0,block:0,
            blocks:vec![],related:None,confirm:false,message:"Reading a private snapshot…".into(),work:Some(rx)}
    }

    pub fn poll(&mut self)->bool{
        let Some(rx)=&self.work else{return false};
        let result=match rx.try_recv(){
            Ok(r)=>r,Err(mpsc::TryRecvError::Empty)=>return false,
            Err(_)=>Err("Could not finish the file operation.".into()),
        };
        self.work=None;
        match result{
            Ok(Outcome::Read(snapshot))=>{
                self.snapshot=Some(Arc::new(snapshot));
                self.select(if self.sample{"records/task/T2.json"}else{"manifest.json"});
                self.message="Read-only snapshot. Changes require review.".into();
            }
            Ok(Outcome::Saved(path))=>{
                self.message="Private checkout saved. Originals unchanged.".into();
                #[cfg(not(test))]
                if let Ok(mut c)=std::process::Command::new("/usr/bin/open").arg(&path).spawn(){
                    std::thread::spawn(move||{let _=c.wait();});
                }
                #[cfg(test)]
                assert!(path.join("AGENTS.md").is_file());
            }
            Err(e)=>self.message=e,
        }
        true
    }

    pub fn select(&mut self,path:&str){
        let Some(snapshot)=self.snapshot.as_ref() else{return};
        let file=snapshot.files.get(path);
        let dir=if file.is_some(){path.rsplit_once('/').map_or("",|v|v.0)}else{path.trim_matches('/')};
        let Ok(parent)=snapshot.browse(dir) else{return};
        self.entries=parent["entries"].as_array().into_iter().flatten().filter_map(|j|j.as_str().map(str::to_owned)).collect();
        self.dir=dir.into();
        self.path=path.into();
        self.block=0;
        self.page=self.entries.iter().position(|n|path.rsplit('/').next()==Some(n)).unwrap_or(0)/8;
        self.confirm=false;
        self.related=path.strip_prefix("records/").map(|p|format!("links/{p}"))
            .or_else(||path.strip_prefix("links/").map(|p|format!("records/{p}")))
            .or_else(||path.strip_prefix("workflows/").map(|p|format!("watches/{p}")))
            .filter(|p|snapshot.files.contains_key(p));
        self.blocks.clear();
        if let Some(body)=file{
            // Wrap only the visible page in the renderer. Keep this preview bounded.
            let mut line=String::new();
            for ch in body.chars().take(32768){
                if ch=='\n' || (line.len()>=58 && !path.starts_with("links/")){
                    self.blocks.push(std::mem::take(&mut line));
                }
                if ch!='\n'{line.push(ch);}
            }
            self.blocks.push(line);
            if body.chars().take(32769).count()>32768{self.blocks.push("Preview limited. Export to see the rest.".into());}
        }
    }

    pub fn turn(&mut self,by:isize){
        self.block=self.block.saturating_add_signed(by).min(self.blocks.len().saturating_sub(1)/13);
    }

    fn export(&mut self){
        if !self.confirm || self.work.is_some(){return}
        let Some(snap)=self.snapshot.clone() else{return};
        self.confirm=false;
        let root=db_path().with_file_name("Checkouts");
        let sample=self.sample;
        self.message="Creating a private folder…".into();
        self.work=Some(work(move||{
            if !sample{
                let db=Store::open(&db_path(),None).map_err(|e|e.message)?;
                let cursor=db.workspace_batch(&json!({"paths":["manifest.json"],"at":snap.at,"world_revision":snap.world_revision}));
                cursor.map_err(|_|"Access or records changed. Refresh the snapshot first.".to_owned())?;
            }
            fs_private(&root).map_err(|e|e.to_string())?;
            let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
            let to=root.join(format!("{}-{}-{stamp}",if sample{"sample"}else{"company"},snap.at));
            snap.write_new(&to).map_err(|e|e.message)?;
            Ok(Outcome::Saved(to))
        }));
    }
}

impl App {
    pub(super) fn tree_action(&mut self,c:Command){
        if let Command::Open(sample)=c{
            self.book.tree=Some(Browser::open(sample));
            return
        }
        let Some(tree)=self.book.tree.as_mut() else{return};
        match c{
            Command::Open(_)=>{},
            Command::SelectPrev=>tree.turn(-1), Command::SelectNext=>tree.turn(1),
            Command::Close=>self.book.tree=None,
            Command::Select(p)=>tree.select(&p),
            Command::Previous=>tree.page=tree.page.saturating_sub(1),
            Command::Next=>tree.page=(tree.page+1).min(tree.entries.len().saturating_sub(1)/8),
            Command::Up=>{
                let parent=tree.dir.rsplit_once('/').map_or("",|x|x.0).to_owned();
                tree.select(&parent);
            }
            Command::Copy=>tree.message=if clip_set(&tree.path){"Virtual path copied.".into()}else{"Could not copy the path.".into()},
            Command::Export=>tree.confirm=true,
            Command::Cancel=>tree.confirm=false,
            Command::Confirm=>tree.export(),
        }
    }
}
