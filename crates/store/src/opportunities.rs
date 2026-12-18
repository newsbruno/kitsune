//! Local suggestions for visible status columns. No row contents enter prompts.
use super::*;
use medium_kernel::records::invalid;

const AUTHOR: &str = "kitsune";
const LIMIT: usize = 500;

fn item(expr: &J) -> Option<usize> {
    let index = expr.get(2)?.as_u64()?;
    (index < 64 && expr == &json!(["get",["item"],index])).then_some(index as usize)
}

// A status can be text stored in the row, or an index into the displayed stage names.
fn status_column(expr: &J) -> Option<(usize, Option<&[J]>)> {
    let expr = if expr.get(0)? == "cat" { expr.get(1)? } else { expr };
    if let Some(i) = item(expr) { return Some((i,None)) }
    if expr.get(0)? != "get" { return None }
    let names = expr.get(1)?.as_array()?;
    if names.first()? != "list" || names.len()>33 { return None }
    Some((item(expr.get(2)?)?,Some(&names[1..])))
}

fn detect(world: &World, space: &str) -> Option<J> {
    if space == "origin" { return None }
    let nodes = world.space(space).ok()?;
    let status = ["status","stage","priority_status"].into_iter()
        .find_map(|key| nodes.get(key).filter(|n| n["kind"]=="text"))?;
    let target = ["tip","subtitle","hint"].into_iter().find(|key| {
        nodes.get(*key).is_some_and(|n| n["kind"]=="text" && n["text"].is_string()
            && ["edit","secret","action","each","show"].iter().all(|k| n.get(*k).is_none())
            && !nodes.values().any(|v|super::adapt::referenced(v,key)))
    })?;
    let row = nodes.get(status["in"].as_str()?)?;
    let source = row["each"].get(1)?.as_str()?;
    if row["each"] != json!(["@",source,"value"]) { return None }
    let state = nodes.get(source)?;
    if state["kind"]!="state" || ["source","secret","shared","private","password"].iter().any(|k|state.get(*k).is_some()) {return None}
    let list = state["value"].as_array()?;
    if list.first()? != "list" || !(3..=LIMIT+1).contains(&list.len()) { return None }
    let (col, labels) = status_column(&status["text"])?;
    let rows = &list[1..];
    let mut values = Vec::with_capacity(rows.len());
    for r in rows {
        if r.get(0)?!="list" {return None}
        let v = r.get(col+1)?;
        let label = match labels {
            Some(options) => {
                let i=v.as_f64()?;
                if i.fract()!=0. || i<0. {return None}
                options.get(i as usize)?.as_str()?
            }
            None => v.as_str()?,
        };
        values.push((v,label));
    }
    for (stage, caption, guidance) in [
        ("blocked","Blocked","Review blockers"),
        ("overdue","Overdue","Review deadlines"),
        ("unassigned","Unassigned","Assign owners"),
        ("unpaid","Unpaid","Check receipts"),
        ("new","New leads","Plan follow-ups"),
    ] {
        if stage=="new" && !labels.is_some_and(|opts|opts.contains(&json!("Won")) && opts.contains(&json!("Contacted"))) {continue}
        let Some(&(value, label))=values.iter().find(|(_,s)|s.eq_ignore_ascii_case(stage)) else{continue};
        let count=values.iter().filter(|(v,_)|*v==value).count();
        if count<2 {continue}
        let caption=if stage=="unpaid" && labels.is_some_and(|l|l.contains(&json!("Reminded"))) {
            "No reminder yet"
        } else { caption };
        let request=json!({"author":AUTHOR,"space":space,"id":target,"text":caption,
            "count":{"source":source,"column":col,"equals":value},
            "rule":{"at_least":1,"above":guidance,"below":"None pending"}});
        return Some(json!({"text":format!("{count} of {} rows show “{label}”. Show a live count and a next step here?",rows.len()),
            "options":[{"label":"Preview change","ask":"Preview this local rule"}],
            "steps":[format!("While any remain, show “{guidance}”. Otherwise show “None pending”.")],
            "input":"","fields":[],"local_rule":request}));
    }
    None
}

impl Store {
    /// Run on entry or a new revision, never from the frame timer.
    pub fn refresh_opportunity(&self, world:&World, space:&str, rev:i64)->Result<(),Reject>{
        if space=="origin" {return Ok(())}
        self.record_actor(true)?;
        let candidate=detect(world,space);
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Deferred).map_err(sql)?;
        if self.head()?!=rev {return Ok(())}
        let prior:Option<(i64,String,String)>=tx.query_row(
            "SELECT id,status,shape FROM signal WHERE space=? AND author=? AND verb='suggest'
             AND json_valid(shape) AND json_type(shape,'$.local_rule')='object' ORDER BY id DESC LIMIT 1",
             params![space,AUTHOR],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(sql)?;
        if let Some((id,status,body))=prior {
            let old:J=serde_json::from_str(&body).map_err(|_|invalid("Unreadable suggestion"))?;
            if status=="open" && candidate.as_ref()==Some(&old){return Ok(())}
            if matches!(status.as_str(),"dismissed"|"taken") &&
                candidate.as_ref().is_some_and(|v|v["local_rule"]==old["local_rule"]) {return Ok(())}
            if status=="open" {
                // Preserve the card ID while the evidence changes, without accumulating history.
                if let Some(next)=candidate.as_ref().filter(|v|v["local_rule"]==old["local_rule"]) {
                    tx.execute("UPDATE signal SET shape=? WHERE id=?",params![next.to_string(),id]).map_err(sql)?;
                    return tx.commit().map_err(sql)
                }
                tx.execute("UPDATE signal SET status='replaced' WHERE id=?",[id]).map_err(sql)?;
            }
        }
        if let Some(body)=candidate {
            tx.execute("INSERT INTO signal(at,author,verb,space,entity,shape,status)
                VALUES(unixepoch('subsec'),?,'suggest',?,?,?,'open')",
                params![AUTHOR,space,body["local_rule"]["id"].as_str(),body.to_string()]).map_err(sql)?;
        }
        tx.commit().map_err(sql)
    }

    pub fn preview_opportunity(&self,id:i64,space:&str,rev:i64)->Result<J,Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        self.record_actor(true)?;
        let stale=||invalid("This suggestion changed. Review the latest data.");
        let raw:String=tx.query_row("SELECT shape FROM signal WHERE id=? AND space=? AND author=? AND verb='suggest' AND status='open'",
            params![id,space,AUTHOR],|r|r.get(0)).optional().map_err(sql)?.ok_or_else(stale)?;
        let (head,w)=self.read()?;
        let body=detect(&w,space).ok_or_else(stale)?;
        if head!=rev || raw!=body.to_string(){return Err(stale())}
        let mut request=body["local_rule"].clone();
        request["base"]=json!(head);
        let result=self.adapt_in(&tx,&request,head,&w)?;
        tx.execute("UPDATE proposal SET note='Live status count' WHERE id=?",[result["proposal"].as_i64()]).map_err(sql)?;
        tx.execute("UPDATE signal SET status='taken' WHERE id=?",[id]).map_err(sql)?;
        tx.commit().map_err(sql)?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Store {
        let mut db=Store::memory(None).unwrap();
        db.commit(&json!({"base":0,"author":"builder","ops":[
            {"op":"space","space":"work"},
            {"op":"create","space":"work","id":"tip","node":{"kind":"text","text":"Check the team queue"}},
            {"op":"create","space":"work","id":"tasks","node":{"kind":"state","value":["list",
                ["list","private name","Blocked"],["list","B","Blocked"],["list","C","Done"]]}},
            {"op":"create","space":"work","id":"row","node":{"kind":"group","layout":"row","each":["@","tasks","value"]}},
            {"op":"create","space":"work","id":"status","node":{"kind":"text","in":"row","text":["get",["item"],1]}}
        ]})).unwrap();
        db
    }

    fn refresh(db:&Store)->Vec<board::Signal>{
        let (rev,w)=db.read().unwrap();
        db.refresh_opportunity(&w,"work",rev).unwrap();
        db.signals(true)
    }

    #[test]
    fn suggestion_is_local_and_approved_count_tracks_rows(){
        let mut db=sample();
        let card=refresh(&db).pop().unwrap();
        assert!(!card.shape.unwrap().to_string().contains("private name"));
        assert_eq!(refresh(&db)[0].id,card.id);
        assert!(db.proposals("pending").unwrap().is_empty());
        let preview=db.preview_opportunity(card.id,"work",1).unwrap();
        assert_eq!(preview["after"],"Blocked · 2 · Review blockers");
        assert_eq!(db.head().unwrap(),1);
        assert!(db.preview_opportunity(card.id,"work",1).is_err());
        assert!(refresh(&db).is_empty());
        db.decide(preview["proposal"].as_i64().unwrap(),true).unwrap();
        db.commit(&json!({"base":2,"author":"builder","ops":[{"op":"patch","space":"work","id":"tasks",
            "fields":{"value":["list",["list","A","Done"]]}}]})).unwrap();
        let (_,w)=db.read().unwrap();
        assert_eq!(project(w.space("work").unwrap(),&w.library,0.).unwrap().get("tip","text").unwrap().text(),"Blocked · 0 · None pending");
        assert!(refresh(&db).is_empty());
    }

    #[test]
    fn dismissal_and_stale_cards_do_not_queue_changes(){
        let mut db=sample();
        let id=refresh(&db)[0].id;
        db.commit(&json!({"base":1,"author":"builder","ops":[{"op":"patch","space":"work","id":"tasks",
            "fields":{"value":["list",["list","A","Blocked"]]}}]})).unwrap();
        assert!(db.preview_opportunity(id,"work",1).is_err());
        assert!(refresh(&db).is_empty());
        let mut db=sample();
        let id=refresh(&db)[0].id;
        db.close_suggestion(id,"dismissed");
        assert!(refresh(&db).is_empty());
        assert!(db.preview_opportunity(id,"work",1).is_err());
        assert!(db.proposals("pending").unwrap().is_empty());
    }

    #[test]
    fn ignore_unbound_sensitive_and_oversized_lists(){
        let db=sample();
        let (_,w)=db.read().unwrap();
        for key in ["secret","source","shared","private"] {
            let mut copy=w.clone();
            copy.spaces.get_mut("work").unwrap()["tasks"][key]=json!(true);
            assert!(detect(&copy,"work").is_none());
        }
        let mut copy=w.clone();
        copy.spaces.get_mut("work").unwrap()["status"]["text"]=json!("Blocked");
        assert!(detect(&copy,"work").is_none());
        let mut big=w;
        big.spaces.get_mut("work").unwrap()["tasks"]["value"].as_array_mut().unwrap()
            .extend(vec![json!(["list","A","Blocked"]);LIMIT]);
        assert!(detect(&big,"work").is_none());
    }
}
