// Local desktop preferences. A saved sentence alone never starts a watch.
use super::*;
use std::path::Path;

pub(super) const INIT:&str="
CREATE TABLE IF NOT EXISTS local_rules(
 id INTEGER PRIMARY KEY AUTOINCREMENT, owner TEXT NOT NULL, space TEXT NOT NULL,
 path TEXT NOT NULL, sentence TEXT NOT NULL, token TEXT NOT NULL,
 UNIQUE(owner,space,path));
CREATE TABLE IF NOT EXISTS local_rule_log(
 id INTEGER PRIMARY KEY, rule INTEGER NOT NULL, happened TEXT NOT NULL, message TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS local_rule_recent ON local_rule_log(rule,id);";

fn append(db:&Connection,id:i64,message:&str)->Result<(),Reject>{
    let short:String=message.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(180).collect();
    db.execute("INSERT INTO local_rule_log(rule,happened,message) VALUES(?,datetime('now'),?)",
        params![id,short]).map_err(sql)?;
    db.execute("DELETE FROM local_rule_log WHERE rule=?1 AND id NOT IN
        (SELECT id FROM local_rule_log WHERE rule=?1 ORDER BY id DESC LIMIT 20)",[id]).map_err(sql)?;
    Ok(())
}

pub(super) fn receipt(db:&Connection,owner:&str,token:&str,count:usize)->Result<(),Reject>{
    let id=db.query_row("SELECT id FROM local_rules WHERE owner=? AND token=?",params![owner,token],
        |r|r.get::<_,i64>(0)).optional().map_err(sql)?.ok_or_else(||invalid("Rule changed. Review it again."))?;
    append(db,id,&format!("Saved {count} new {}",if count==1{"deal"}else{"deals"}))
}

impl Store {
    pub fn approve_local_rule(&self,owner:&str,space:&str,path:&Path,sentence:&str)->Result<String,Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        let path=path.to_str().ok_or_else(||invalid("Check the file name."))?;
        if self.record_actor(true)?!=owner || sentence.is_empty() || sentence.len()>100{
            return Err(invalid("Check the approving owner and rule."))
        }
        let token=studio::new_id(&tx,"watch")?;
        let id:i64=tx.query_row("INSERT INTO local_rules(owner,space,path,sentence,token) VALUES(?,?,?,?,?)
            ON CONFLICT(owner,space,path) DO UPDATE SET sentence=excluded.sentence,token=excluded.token RETURNING id",
            params![owner,space,path,sentence,token],|r|r.get(0)).map_err(sql)?;
        append(&tx,id,&format!("Approved · {sentence}"))?;
        tx.commit().map_err(sql)?;
        Ok(token)
    }

    pub fn pause_local_rule(&self,token:&str,reason:&str)->Result<(),Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        let id=tx.query_row("UPDATE local_rules SET token='' WHERE token=? AND token<>'' RETURNING id",
            [token],|r|r.get::<_,i64>(0)).optional().map_err(sql)?;
        if let Some(id)=id{append(&tx,id,reason)?;}
        tx.commit().map_err(sql)
    }

    pub fn local_rules(&self)->Result<Vec<J>,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        let owner=self.record_actor(true)?;
        let mut list=tx.prepare("SELECT id,space,path,sentence FROM local_rules WHERE owner=? ORDER BY id DESC").map_err(sql)?;
        let mut history=tx.prepare("SELECT strftime('%Y-%m-%d %H:%M',happened,'localtime'),message
            FROM local_rule_log WHERE rule=? ORDER BY id DESC LIMIT 20").map_err(sql)?;
        let mut rows=list.query([owner]).map_err(sql)?;
        let mut result=Vec::new();
        while let Some(r)=rows.next().map_err(sql)?{
            let id:i64=r.get(0).map_err(sql)?;
            let events=history.query_map([id],|e|Ok(json!([e.get::<_,String>(0)?,e.get::<_,String>(1)?])))
                .map_err(sql)?.collect::<Result<Vec<_>,_>>().map_err(sql)?;
            result.push(json!({"id":id,"space":r.get::<_,String>(1).map_err(sql)?,
                "path":r.get::<_,String>(2).map_err(sql)?,"sentence":r.get::<_,String>(3).map_err(sql)?,"events":events}));
        }
        Ok(result)
    }

    pub fn forget_local_rule(&self,id:i64)->Result<(),Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        if tx.execute("DELETE FROM local_rules WHERE id=? AND owner=?",params![id,self.record_actor(true)?]).map_err(sql)?!=1{
            return Err(invalid("This rule is unavailable."))
        }
        tx.execute("DELETE FROM local_rule_log WHERE rule=?",[id]).map_err(sql)?;
        tx.commit().map_err(sql)
    }
}

#[test]
fn settings_reopen_paused_and_log_is_bounded(){
    let file=std::env::temp_dir().join(format!("kitsune-rule-{}-test.sqlite",std::process::id()));
    let path=Path::new("sales.csv");
    let db=Store::open(&file,None).unwrap();
    let mut token=String::new();
    for _ in 0..24{token=db.approve_local_rule("local","sales",path,"Save new orders").unwrap();}
    db.pause_local_rule(&token,"Stopped").unwrap();
    drop(db);
    let db=Store::open(&file,None).unwrap();
    let list=db.local_rules().unwrap();
    assert_eq!(list.len(),1);
    assert_eq!(list[0]["events"].as_array().unwrap().len(),20);
    assert_eq!(list[0]["events"][0][1],"Stopped");
    assert!(receipt(&db.db,"local",&token,1).is_err());
    db.forget_local_rule(list[0]["id"].as_i64().unwrap()).unwrap();
    assert!(db.local_rules().unwrap().is_empty());
    drop(db);
    std::fs::remove_file(file).unwrap();
}

impl Store {
    pub fn alert_owner(&self)->Result<String,Reject>{self.record_actor(true)}

    // Local calendar dates avoid counting elapsed hours across a daylight saving change.
    pub fn alert_window(&self,days:u8)->Result<(String,String),Reject>{
        self.db.query_row("SELECT date('now','localtime'), date('now','localtime',?1 || ' days')",
            [days],|r|Ok((r.get(0)?,r.get(1)?))).map_err(sql)
    }

    pub fn log_alert(&self,token:&str,owner:&str,message:&str)->Result<(),Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        if self.record_actor(true)?!=owner || token.is_empty(){return Err(invalid("Check the approving owner."))}
        let id=tx.query_row("SELECT id FROM local_rules WHERE owner=? AND token=?",params![owner,token],
            |r|r.get::<_,i64>(0)).optional().map_err(sql)?.ok_or_else(||invalid("Rule changed. Review it again."))?;
        append(&tx,id,message)?;
        tx.commit().map_err(sql)
    }
}

#[test]
fn local_alert_windows_and_revocation(){
    let db=Store::memory(None).unwrap();
    let (today,end)=db.alert_window(0).unwrap();
    assert_eq!(today,end);
    assert!(db.alert_window(7).unwrap().1>today);
    let token=db.approve_local_rule("local","a",Path::new("a.csv"),"Invoice alerts").unwrap();
    assert!(db.log_alert(&token,"wrong","test").is_err());
    db.log_alert(&token,"local","Two due").unwrap();
    db.pause_local_rule(&token,"Paused").unwrap();
    assert!(db.log_alert(&token,"local","late").is_err());
    assert_eq!(db.local_rules().unwrap()[0]["events"][1][1],"Two due");
}
