//! A single local, owner-enabled workflow. Runs under the writer's transaction.
//! Never start a model, contact a client or accept a proposal here.
use super::*;

pub(super) const INIT:&str="
CREATE TABLE IF NOT EXISTS sales_policy(
    slot INTEGER PRIMARY KEY CHECK(slot=1), owner TEXT NOT NULL, proposal INTEGER, deal TEXT,
    issue TEXT);
CREATE TABLE IF NOT EXISTS sales_skips(deal TEXT PRIMARY KEY, version INTEGER NOT NULL);";

fn withdraw(db:&Connection)->Result<(),Reject>{
    db.execute("UPDATE record_reviews SET status='stale' WHERE status='pending'
        AND id=(SELECT proposal FROM sales_policy WHERE slot=1)",[]).map_err(sql)?;
    db.execute("UPDATE sales_policy SET proposal=NULL,deal=NULL WHERE slot=1",[]).map_err(sql)?;
    Ok(())
}

impl Store {
    pub fn sales_workflow(&self)->Result<J,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(true)?;
        tx.query_row("SELECT owner,proposal,deal,issue FROM sales_policy WHERE slot=1",[],|r|
            Ok(json!({"enabled":true,"owner":r.get::<_,String>(0)?,"proposal":r.get::<_,Option<i64>>(1)?,
                "deal":r.get::<_,Option<String>>(2)?,"issue":r.get::<_,Option<String>>(3)?})))
            .optional().map_err(sql).map(|v|v.unwrap_or(json!({"enabled":false})))
    }

    pub fn set_sales_workflow(&mut self,at:i64,enabled:bool)->Result<(),Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        let actor=self.record_actor(true)?;
        check_base(&tx,&json!({"at":at}))?;
        if enabled && tx.query_row("SELECT EXISTS(SELECT 1 FROM sales_policy WHERE owner=?)",[&actor],|r|r.get::<_,bool>(0)).map_err(sql)?{
            reconcile(&tx)?;
            return tx.commit().map_err(sql)
        }
        withdraw(&tx)?;
        tx.execute("DELETE FROM sales_policy",[]).map_err(sql)?;
        if enabled {
            // A custom view with a familiar name is insufficient evidence.
            for def in Area::Sales.definitions(){
                let matches=match def["op"].as_str(){
                    Some("define")=>fields(&tx,name(&def,"type")?)?==def["fields"],
                    Some("view")=>views::load(&tx,"next_steps")?==def["query"],
                    Some("watch")=>{
                        let rule=decode(tx.query_row("SELECT rule FROM record_watches WHERE name='follow_up'",[],|r|r.get(0)).map_err(sql)?)?;
                        ["view","confirmed","hint"].iter().all(|k|rule[*k]==def[*k])
                    }
                    _=>false,
                };
                if !matches{return Err(invalid("This workflow requires the built-in sales rules."))}
            }
            tx.execute("INSERT INTO sales_policy(slot,owner) VALUES(1,?)",[actor]).map_err(sql)?;
            reconcile(&tx)?;
        }
        tx.commit().map_err(sql)
    }
}

// A bad draft must not prevent an otherwise valid business write.
pub(super) fn refresh(db:&Connection)->Result<(),Reject>{
    if !db.query_row("SELECT EXISTS(SELECT 1 FROM sales_policy)",[],|r|r.get::<_,bool>(0)).map_err(sql)?{return Ok(())}
    db.execute_batch("SAVEPOINT sales_run").map_err(sql)?;
    if reconcile(db).is_err(){
        db.execute_batch("ROLLBACK TO sales_run").map_err(sql)?;
        withdraw(db)?;
        db.execute("UPDATE sales_policy SET issue='Check the sales rules and refresh before continuing.'",[]).map_err(sql)?;
    }
    db.execute_batch("RELEASE sales_run").map_err(sql)
}

fn reconcile(db:&Connection)->Result<(),Reject>{
    let (owner,current,deal):(String,Option<i64>,Option<String>)=db.query_row(
        "SELECT owner,proposal,deal FROM sales_policy WHERE slot=1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(sql)?;
    let valid:bool=db.query_row("SELECT (?1='local' AND NOT EXISTS(SELECT 1 FROM member))
        OR EXISTS(SELECT 1 FROM member WHERE id=?1 AND role='owner')",[&owner],|r|r.get(0)).map_err(sql)?;
    if !valid {
        withdraw(db)?;
        db.execute("DELETE FROM sales_policy",[]).map_err(sql)?;
        return Ok(())
    }
    let rows=decode(db.query_row("SELECT result FROM record_watches WHERE name='follow_up'",[],|r|r.get(0)).map_err(sql)?)?;
    let rows=rows.as_array().ok_or_else(||invalid("Sales report unavailable"))?;
    db.execute("UPDATE sales_policy SET issue=NULL WHERE issue IS NOT NULL",[]).map_err(sql)?;
    if let (Some(id),Some(key))=(current,deal){
        let (status,body,deps):(String,String,String)=db.query_row(
            "SELECT status,body,dependencies FROM record_reviews WHERE id=?",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(sql)?;
        if let Some(row)=rows.iter().find(|r|r["id"]==key && r["status"]=="missing"){
            if status=="rejected"{
                db.execute("INSERT OR REPLACE INTO sales_skips VALUES(?,?)",params![key,row["version"].as_i64()]).map_err(sql)?;
            }else if status=="pending" && dependencies(db,decode(body)?["ops"].as_array().ok_or_else(||invalid("Invalid sales proposal"))?)?==decode(deps)?{
                return Ok(())
            }
        }
        withdraw(db)?;
    }
    // Give manual work priority and keep the review queue bounded.
    if db.query_row("SELECT EXISTS(SELECT 1 FROM record_reviews WHERE status='pending')",[],|r|r.get::<_,bool>(0)).map_err(sql)?{return Ok(())}
    let mut skipped=db.prepare_cached("SELECT EXISTS(SELECT 1 FROM sales_skips WHERE deal=? AND version=?)").map_err(sql)?;
    for row in rows.iter().filter(|r|r["status"]=="missing"){
        let key=name(row,"id")?;
        if skipped.query_row(params![key,row["version"].as_i64()],|r|r.get::<_,bool>(0)).map_err(sql)?{continue}
        let body=decode(db.query_row("SELECT body FROM records WHERE kind='deal' AND id=?",[key],|r|r.get(0)).map_err(sql)?)?;
        let title=body["title"].as_str().ok_or_else(||invalid("Missing title"))?;
        let title:String=title.chars().take(160).collect();
        let req=json!({"at":sequence(db)?,"request_id":studio::new_id(db,"auto")?,
            "reason":"Automatic draft. This open deal has no follow-up or unlinked call. No message will be sent.",
            "ops":[{"op":"put","type":"task","id":studio::new_id(db,"task")?,"version":0,
                "fields":{"deal":key,"contact":body["contact"],"title":format!("Follow up on {title}"),"done":false}}]});
        let review=queue(db,&owner,&req)?;
        db.execute("UPDATE sales_policy SET proposal=?,deal=? WHERE slot=1",params![review["proposal"].as_i64(),key]).map_err(sql)?;
        break
    }
    Ok(())
}
