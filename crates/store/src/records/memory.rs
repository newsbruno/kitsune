// Compact, company-local index of native guided decisions. No prompts or file contents.
use super::*;

pub(super) const INIT:&str="
CREATE TABLE IF NOT EXISTS decision_memory(
 seq INTEGER PRIMARY KEY, topic TEXT NOT NULL, client TEXT NOT NULL,
 reference TEXT NOT NULL, kind TEXT NOT NULL, target TEXT NOT NULL);";

pub(super) fn remember(db:&Connection,seq:i64,plan:&J)->Result<(),Reject>{
    let Some(m)=plan.get("memory") else{return Ok(())};
    let target=&plan["target"];
    let field=|v:&J|v.as_str().filter(|s|!s.trim().is_empty() && s.len()<=256 && !s.chars().any(char::is_control))
        .map(str::to_owned).ok_or_else(||invalid("Check the decision details."));
    if plan["request"]["ops"].as_array().and_then(|v|v.last())!=Some(target){
        return Err(invalid("Review the decision before saving."))
    }
    db.execute("INSERT INTO decision_memory VALUES(?,?,?,?,?,?)",
        params![seq,field(&m["topic"])?,field(&m["client"])?,field(&m["reference"])?,
            field(&target["type"])?,field(&target["id"])?]).map_err(sql)?;
    db.execute("DELETE FROM decision_memory WHERE seq <= (SELECT seq FROM decision_memory ORDER BY seq DESC LIMIT 1 OFFSET 100)",[]).map_err(sql)?;
    Ok(())
}

impl Store{
    pub fn decision_history(&self)->Result<Vec<J>,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(true)?;
        self.history_in(&tx)
    }

    pub(super) fn history_in(&self,tx:&Connection)->Result<Vec<J>,Reject>{
        let mut stmt=tx.prepare("SELECT m.seq,m.topic,m.client,m.reference,m.kind,
          strftime('%Y-%m-%d %H:%M',e.created,'localtime'),r.body,
          CASE WHEN m.kind='flow_kit_reviews' THEN EXISTS(
            SELECT 1 FROM record_links l JOIN records p ON p.kind=l.kind AND p.id=l.id
            WHERE l.target=m.kind AND l.target_id=m.target AND l.kind='flow_kit_reviews_proof'
            AND json_extract(p.body,'$.active')=1) ELSE 0 END, o.result, strftime('%Y-%m-%d %H:%M',event.created,'localtime'),
          max(0,unixepoch(event.created)-unixepoch(e.created))
          FROM decision_memory m JOIN record_events e ON e.seq=m.seq
          LEFT JOIN decision_results o ON o.decision=m.seq LEFT JOIN record_events event ON event.seq=o.event
          LEFT JOIN records r ON r.kind=m.kind AND r.id=m.target ORDER BY m.seq DESC LIMIT 100").map_err(sql)?;
        let mut q=stmt.query([]).map_err(sql)?;
        let mut rows=Vec::new();
        while let Some(row)=q.next().map_err(sql)?{
            let kind:String=row.get(4).map_err(sql)?;
            let body=row.get::<_,Option<String>>(6).map_err(sql)?.map(decode).transpose()?.unwrap_or(J::Null);
            let active=body["active"]==true;
            let status=match kind.as_str(){
                _ if body.is_null()=>"Record unavailable".to_owned(),
                "reminder"=>if active{"Reminder active"}else{"Reminder closed"}.into(),
                "assignment" if active=>format!("Assigned to {}",body["owner"].as_str().unwrap_or("unknown")),
                "assignment"=>"Assignment closed".into(),
                _=>if row.get::<_,bool>(7).map_err(sql)?{"Note recorded"}else{"Awaiting verification"}.into()
            };
            rows.push(json!({"seq":row.get::<_,i64>(0).map_err(sql)?,"topic":row.get::<_,String>(1).map_err(sql)?,
                "client":row.get::<_,String>(2).map_err(sql)?,"reference":row.get::<_,String>(3).map_err(sql)?,
                "date":row.get::<_,String>(5).map_err(sql)?,"status":status,
                "result":row.get::<_,Option<String>>(8).map_err(sql)?,
                "observed":row.get::<_,Option<String>>(9).map_err(sql)?,
                "elapsed":row.get::<_,Option<i64>>(10).map_err(sql)?}));
        }
        Ok(rows)
    }

    pub fn clear_decision_history(&self,through:i64)->Result<(),Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        self.record_actor(true)?;
        if !trials::current(&tx)?.is_null(){return Err(invalid("Remove the trial in Outcomes before clearing history."))}
        tx.execute("DELETE FROM decision_memory WHERE seq<=?",[through]).map_err(sql)?;
        tx.commit().map_err(sql)
    }
}

#[test]
fn history_survives_restart_and_only_tracks_committed_actions(){
    let path=std::env::temp_dir().join(format!("kitsune-history-{}.db",std::process::id()));
    let mut db=Store::open(&path,None).unwrap();
    let plan=|db:&Store,n:i64|db.resolution_plan(&json!({"action":"remind","at":db.record_cursor().unwrap(),
        "title":format!("INV-{n}"),"client":"Cedar","company":"Studio","cents":100})).unwrap();
    let first=plan(&db,1);
    assert!(db.decision_history().unwrap().is_empty());
    db.confirm_resolution(&first).unwrap();
    db.confirm_resolution(&first).unwrap();
    assert_eq!(db.decision_history().unwrap().len(),1);
    let stale=plan(&db,2);
    let payment=db.live_plan(&json!({"at":1,"step":"pay","id":first["target"]["fields"]["invoice"]})).unwrap();
    db.record_write(&payment["request"],false).unwrap();
    assert!(db.confirm_resolution(&stale).is_err());
    drop(db);
    let mut db=Store::open(&path,None).unwrap();
    let history=db.decision_history().unwrap();
    assert_eq!(history.len(),1);
    assert_eq!(history[0]["status"],"Reminder closed");
    assert_eq!(history[0]["result"],"paid");
    assert!(history[0]["elapsed"].is_number());
    db.confirm_resolution(&plan(&db,3)).unwrap();
    db.clear_decision_history(1).unwrap();
    assert_eq!(db.decision_history().unwrap().len(),1);
    assert_eq!(db.live_board().unwrap()["invoices"].as_array().unwrap().len(),2);
    db.add_member("Owner",None).unwrap();
    let v=db.add_member("Viewer",Some("viewer")).unwrap();
    db.act_as(Some(&v.id));
    assert!(db.decision_history().is_err());
    assert!(db.clear_decision_history(3).is_err());
    drop(db);
    std::fs::remove_file(path).unwrap();
}
