//! Owner-only test connector. Publish a receipt outside the database, never
//! raw record contents. A retry checks the immutable destination first.
use super::*;
use std::fs::{self,File,OpenOptions};
use std::os::unix::fs::{DirBuilderExt,OpenOptionsExt,MetadataExt};
use std::io::{Read,Write};
use std::path::Path;

pub(super) const INIT:&str="
CREATE TABLE IF NOT EXISTS test_outbox(
    proposal INTEGER PRIMARY KEY, event INTEGER UNIQUE NOT NULL, owner TEXT NOT NULL,
    payload TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending',
    attempts INTEGER NOT NULL DEFAULT 0, receipt TEXT);";

pub(super) fn enqueue(tx:&Connection,id:i64,owner:&str,receipt:&J)->Result<J,Reject>{
    let event=receipt["at"].as_i64().ok_or_else(||invalid("Missing approval event"))?;
    let records=receipt["effects"].as_array().ok_or_else(||invalid("Missing effects"))?.iter()
        .map(|r|json!({"type":r["type"],"id":r["id"],"version":r["version"]})).collect::<Vec<_>>();
    let payload=json!({"format":"kitsune-receipt/1","event":event,"proposal":id,"records":records});
    tx.execute("INSERT INTO test_outbox(proposal,event,owner,payload) VALUES(?,?,?,?)",
        params![id,event,owner,payload.to_string()]).map_err(sql)?;
    Ok(json!({"event":event,"destination":"Test receipts"}))
}

pub(super) fn publish(folder:&Path,filename:&str,payload:&str,nonce:&str)->std::io::Result<()>{
    let mut builder=fs::DirBuilder::new();
    if let Err(e)=builder.mode(0o700).create(folder){
        if e.kind()!=std::io::ErrorKind::AlreadyExists{return Err(e)}
    }
    let meta=folder.symlink_metadata()?;
    if !meta.is_dir() || meta.uid()!=unsafe{libc::geteuid()} || meta.mode()&0o077!=0{
        return Err(std::io::Error::other("Use a private receipt folder"))
    }
    let dest=folder.join(filename);
    if !dest.try_exists()?{
        let tmp=folder.join(nonce);
        let mut f=OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        let saved=(||{
            f.write_all(payload.as_bytes())?;
            f.sync_all()?;
            match fs::hard_link(&tmp,&dest){
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>Ok(()),
                result=>result,
            }
        })();
        let _=fs::remove_file(tmp);
        saved?;
    }
    let file=OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(&dest)?;
    if !file.metadata()?.is_file(){return Err(std::io::Error::other("Invalid destination"))}
    let mut bytes=Vec::new();
    file.take(payload.len() as u64+1).read_to_end(&mut bytes)?;
    if bytes!=payload.as_bytes(){return Err(std::io::Error::other("Receipt conflict"))}
    File::open(folder)?.sync_all()
}

impl Store{
    pub fn test_receipts(&self)->Result<J,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(true)?;
        let mut stmt=tx.prepare("SELECT proposal,event,status,attempts,receipt FROM test_outbox
            ORDER BY status='delivered', event DESC LIMIT 20").map_err(sql)?;
        let rows=stmt.query_map([],|r|Ok(json!({"proposal":r.get::<_,i64>(0)?,"event":r.get::<_,i64>(1)?,
            "status":r.get::<_,String>(2)?,"attempts":r.get::<_,i64>(3)?,"file":r.get::<_,Option<String>>(4)?})))
            .map_err(sql)?.collect::<Result<Vec<_>,_>>().map_err(sql)?;
        Ok(json!(rows))
    }

    pub fn deliver_test_receipt(&mut self,id:i64)->Result<J,Reject>{
        let path=self.db.path().filter(|s|!s.is_empty()).ok_or_else(||invalid("Use a saved company for receipts"))?;
        let folder=Path::new(path).with_file_name("Test receipts");
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        self.record_actor(true)?;
        let (event,payload):(i64,String)=tx.query_row("SELECT event,payload FROM test_outbox WHERE proposal=?",
            [id],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(sql)?.ok_or_else(||invalid("No approved test delivery"))?;
        let filename=format!("{}-{event}.json",workspace::identity(&tx)?);
        let tmp=studio::new_id(&tx,"pending")?;
        tx.execute("UPDATE test_outbox SET attempts=attempts+1,status='checking' WHERE proposal=?",[id]).map_err(sql)?;
        tx.commit().map_err(sql)?;
        // No database lock while communicating with the receiver.
        let saved=publish(&folder,&filename,&payload,&tmp);
        let status=if saved.is_ok(){"delivered"}else{"needs_review"};
        self.db.execute("UPDATE test_outbox SET status=?,receipt=? WHERE proposal=?",
            params![status,saved.is_ok().then_some(&filename),id]).map_err(sql)?;
        saved.map_err(|_|Reject::new("receipt_pending","Saved locally. Check the Test receipts folder, then retry."))?;
        Ok(json!({"proposal":id,"status":status,"file":filename,"event":event}))
    }
}
