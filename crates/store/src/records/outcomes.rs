// A compact index for subsequent events. No replay of the unbounded event log.
use super::*;

pub(super) const INIT:&str="
CREATE TABLE IF NOT EXISTS decision_results(
 decision INTEGER PRIMARY KEY, event INTEGER NOT NULL, result TEXT NOT NULL,
 evidence TEXT NOT NULL);
CREATE TRIGGER IF NOT EXISTS forget_decision_result AFTER DELETE ON decision_memory
 BEGIN DELETE FROM decision_results WHERE decision=old.seq; END;";

pub(super) fn observe(db:&Connection,seq:i64,effects:&J)->Result<(),Reject>{
    let Some(ops)=effects.as_array() else{return Ok(())};
    if !ops.iter().any(|op|matches!(op["type"].as_str(),
        Some("invoice"|"reminder"|"assignment"|"project"|"flow_kit_reviews_proof")) && op.get("after").is_some()){
        return Ok(())
    }
    if !db.query_row("SELECT EXISTS(SELECT 1 FROM decision_memory)",[],|r|r.get::<_,bool>(0)).map_err(sql)?{return Ok(())}
    let mut closed=BTreeSet::new();
    for op in ops{
        let (Some(kind),Some(id))=(op["type"].as_str(),op["id"].as_str()) else{continue};
        let (a,b)=(&op["before"],&op["after"]);
        if matches!(kind,"reminder"|"assignment"){
            let link=if kind=="reminder"{"invoice"}else{"project"};
            if a[link]!=b[link] || b["active"]==true && a["active"]!=true{
                db.execute("DELETE FROM decision_results WHERE decision IN
                    (SELECT seq FROM decision_memory WHERE kind=? AND target=?)",params![kind,id]).map_err(sql)?;
            }
            if kind=="reminder" && a["active"]==true && b["active"]==false && a[link]==b[link]{
                closed.insert(id);
            }
        }
    }
    for op in ops{
        let (Some(kind),Some(id))=(op["type"].as_str(),op["id"].as_str()) else{continue};
        let (a,b)=(&op["before"],&op["after"]);
        if kind=="flow_kit_reviews_proof"{
            if b["active"]!=true || a["item"]!=b["item"]{
                db.execute("DELETE FROM decision_results WHERE result='note' AND evidence=?",[id]).map_err(sql)?;
            }
            if b["active"]==true && (a["active"]!=true || a["item"]!=b["item"]){
                if let Some(item)=b["item"].as_str(){
                    db.execute("INSERT OR IGNORE INTO decision_results
                        SELECT seq,?1,'note',?2 FROM decision_memory WHERE kind='flow_kit_reviews' AND target=?3 AND seq<?1",
                        params![seq,id,item]).map_err(sql)?;
                }
            }
            continue
        }
        let (child,result)=match kind{
            "invoice"=>("reminder","paid"),"project"=>("assignment","closed"),_=>continue,
        };
        if a["open"]==b["open"] && a["client"]==b["client"] && a["title"]==b["title"] && a["cents"]==b["cents"]{continue}
        db.execute("DELETE FROM decision_results WHERE result=? AND evidence=?",params![result,id]).map_err(sql)?;
        if a["open"]!=true || b["open"]!=false || a["client"]!=b["client"] || a["title"]!=b["title"] || a["cents"]!=b["cents"]{continue}
        let mut stmt=db.prepare_cached("SELECT m.seq,m.target,m.reference,m.client
            FROM decision_memory m JOIN record_links l ON l.kind=m.kind AND l.id=m.target
            JOIN records r ON r.kind=m.kind AND r.id=m.target
            WHERE m.kind=? AND l.target=? AND l.target_id=? AND l.field=? AND m.seq<?
            AND (m.kind='reminder' OR json_extract(r.body,'$.active')=1)
            ORDER BY m.seq DESC").map_err(sql)?;
        let mut matches=stmt.query(params![child,kind,id,kind,seq]).map_err(sql)?;
        while let Some(row)=matches.next().map_err(sql)?{
            let target:String=row.get(1).map_err(sql)?;
            if child=="reminder" && !closed.contains(target.as_str()){continue}
            let title:String=row.get(2).map_err(sql)?;
            let client:String=row.get(3).map_err(sql)?;
            if title.to_lowercase()!=b["title"].as_str().unwrap_or("").to_lowercase() ||
                client.to_lowercase()!=b["client"].as_str().unwrap_or("").to_lowercase(){continue}
            db.execute("INSERT OR REPLACE INTO decision_results VALUES(?,?,?,?)",
                params![row.get::<_,i64>(0).map_err(sql)?,seq,result,id]).map_err(sql)?;
            break
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    fn update(db:&mut Store,kind:&str,id:&str,field:&str,value:bool){
        let at=db.record_cursor().unwrap();
        let q=db.record_query(&json!({"type":kind,"at":at,"where":{"id":id}})).unwrap();
        let r=&q["rows"][0];
        let mut fields=r["fields"].clone();
        fields[field]=json!(value);
        db.record_write(&json!({"at":at,"request_id":format!("test.{at}"),"ops":[
            {"op":"put","type":kind,"id":id,"fields":fields,"version":r["version"]}]}),false).unwrap();
    }

    #[test]
    fn closing_a_reminder_alone_does_not_count_as_payment(){
        let mut db=Store::memory(None).unwrap();
        let p=db.resolution_plan(&json!({"action":"remind","title":"INV-1","client":"A","at":0,"company":"D","cents":300})).unwrap();
        db.confirm_resolution(&p).unwrap();
        let target=&p["target"];
        update(&mut db,"reminder",target["id"].as_str().unwrap(),"active",false);
        assert!(db.decision_history().unwrap()[0]["result"].is_null());
        update(&mut db,"invoice",target["fields"]["invoice"].as_str().unwrap(),"open",false);
        assert!(db.decision_history().unwrap()[0]["result"].is_null());
    }

    #[test]
    fn reopened_work_and_withdrawn_proof_clear_results(){
        let mut db=Store::memory(None).unwrap();
        let p=db.resolution_plan(&json!({"action":"assign","title":"Delivery","owner":"Ana","hours":8,
            "client":"A","at":0,"company":"Studio"})).unwrap();
        db.confirm_resolution(&p).unwrap();
        let id=p["target"]["fields"]["project"].as_str().unwrap();
        update(&mut db,"project",id,"open",false);
        assert_eq!(db.decision_history().unwrap()[0]["result"],"closed");
        update(&mut db,"project",id,"open",true);
        assert!(db.decision_history().unwrap()[0]["result"].is_null());
        let p=db.resolution_plan(&json!({"action":"review","title":"Check delivery","at":3})).unwrap();
        db.confirm_resolution(&p).unwrap();
        let proof=db.proof_draft(4,"flow_kit_reviews",p["target"]["id"].as_str().unwrap(),"Approved").unwrap();
        db.record_write(&proof,true).unwrap();
        assert!(db.decision_history().unwrap()[0]["result"].is_null());
        let proposal=db.record_write(&proof,true).unwrap();
        db.record_decide(proposal["proposal"].as_i64().unwrap(),true).unwrap();
        assert_eq!(db.decision_history().unwrap()[0]["result"],"note");
        update(&mut db,"flow_kit_reviews_proof",proof["ops"][0]["id"].as_str().unwrap(),"active",false);
        assert!(db.decision_history().unwrap()[0]["result"].is_null());
        db.clear_decision_history(99).unwrap();
        assert_eq!(db.db.query_row("SELECT count(*) FROM decision_results",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
}
