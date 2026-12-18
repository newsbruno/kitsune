//! Private workspace links. They confer no agent grants and stay out of app exports.
use crate::Store;
use rusqlite::{params,Result};
use std::path::{Path,PathBuf};

#[derive(Clone,Debug)]
pub struct Link {
    pub path:PathBuf,
    pub stamp:String,
    pub columns:Vec<String>,
    pub summary:String,
}

pub fn stamp(path:&Path)->String{
    use std::os::unix::fs::MetadataExt;
    path.metadata().ok().filter(|m|m.is_file()).map_or_else(String::new,|m|
        format!("{}:{}:{}:{}",m.ino(),m.len(),m.mtime(),m.mtime_nsec()))
}

impl Store {
    fn links_init(&self)->Result<()>{
        self.db.execute_batch("create table if not exists workspace_files (
            space text not null,path text not null,stamp text not null,columns_json text not null,
            summary text not null,primary key(space,path))")
    }
    pub fn link_file(&self,space:&str,l:&Link)->Result<()>{
        self.links_init()?;
        self.db.execute("insert or replace into workspace_files values (?1,?2,?3,?4,?5)",
            params![space,l.path.to_string_lossy(),l.stamp,serde_json::json!(l.columns).to_string(),l.summary])?;
        Ok(())
    }
    pub fn links(&self,space:&str)->Result<Vec<Link>>{
        self.links_init()?;
        let mut q=self.db.prepare("select path,stamp,columns_json,summary from workspace_files where space=?1 order by rowid desc")?;
        q.query_map([space],|r|Ok(Link{path:PathBuf::from(r.get::<_,String>(0)?),stamp:r.get(1)?,
            columns:serde_json::from_str(&r.get::<_,String>(2)?).unwrap_or_default(),summary:r.get(3)?}))?.collect()
    }
    pub fn unlink_file(&self,space:&str,path:&Path)->Result<()>{
        self.links_init()?;
        self.db.execute("delete from workspace_files where space=?1 and path=?2",params![space,path.to_string_lossy()])?;
        Ok(())
    }
}
