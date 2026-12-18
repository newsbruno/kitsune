//! The offline tutorial uses the public record protocol in a separate store.
use super::*;

impl Store {
    pub fn initialize_studio(&mut self) -> Result<(),Reject> {
        let mut seed:J=serde_json::from_str(include_str!("../../../../demo/studio-records.json")).unwrap();
        seed["request_id"]=json!("studio.guided.v1");
        seed["ops"].as_array_mut().unwrap().push(serde_json::from_str(include_str!("../../../../demo/studio-watch.json")).unwrap());
        self.record_write(&seed,false)?;
        Ok(())
    }

    /// Only called on the isolated tutorial. Never infer what an ambiguous task means.
    pub fn studio_draft(&self, id:&str, at:i64) -> Result<J,Reject> {
        let page=self.record_watch()?;
        if page["at"]!=at {return Err(Reject::new("stale_evidence","Refresh the sample before continuing"))}
        let row=page["watches"]["follow_up"]["rows"].as_array().and_then(|v|v.iter().find(|r|r["id"]==id))
            .ok_or_else(||invalid("unknown demo deal"))?;
        let (reason,op)=match id {
            "D1" if row["status"]=="missing" => ("Packaging has no open task. Prepare a local follow-up for Alex.",
                json!({"op":"put","type":"task","id":format!("followup.D1.{at}"),"version":0,
                   "fields":{"title":"Confirm packaging details","contact":"C1","deal":"D1","done":false}})),
            "D2" if row["status"]=="ambiguous" && row["evidence"]["hints"]==json!(["T2"]) => {
                let q=self.record_query(&json!({"type":"task","at":at,"where":{"id":"T2"}}))?;
                let task=&q["rows"][0];
                let mut body=task["fields"].clone();
                if body["contact"]!="C2" || !body["deal"].is_null(){return Err(invalid("call has changed"))}
                body["deal"]=json!("D2");
                ("The reviewer identified the discovery call as a Website task.",
                 json!({"op":"put","type":"task","id":"T2","version":task["version"],"fields":body}))
            }
            _=>return Err(invalid("this example has no matching action")),
        };
        let key:String=self.db.query_row("SELECT lower(hex(randomblob(10)))",[],|r|r.get(0)).map_err(sql)?;
        Ok(json!({"request_id":format!("studio.{key}"),"reason":reason,"at":at,"ops":[op]}))
    }
}

pub(super) fn new_id(db:&Connection,prefix:&str)->Result<String,Reject>{
    let random:String=db.query_row("SELECT lower(hex(randomblob(8)))",[],|r|r.get(0)).map_err(sql)?;
    Ok(format!("{prefix}.{random}"))
}

impl Store {
    /// Human-entered records. Install the sales schema only on the explicit first save.
    pub fn save_deal(&mut self, at:i64, company:&str, client:&str, deal:&str, usd:&str) -> Result<J,Reject> {
        self.save_work(at,Area::Sales,[company,client,deal,usd])
    }

    pub fn follow_up_draft(&self,id:&str,at:i64) -> Result<J,Reject>{
        let report=self.record_watch()?;
        if report["at"]!=at {return Err(Reject::new("stale_evidence","The company changed. Refresh before continuing."))}
        let row=report["watches"]["follow_up"]["rows"].as_array().and_then(|v|v.iter().find(|r|r["id"]==id))
            .ok_or_else(||invalid("Deal not found"))?;
        if row["status"]!="missing" {return Err(invalid("Review the existing evidence first."))}
        let fields=self.record_query(&json!({"type":"deal","where":{"id":id},"at":at}))?["rows"][0]["fields"].clone();
        let title=fields["title"].as_str().ok_or_else(||invalid("Deal has no title"))?;
        Ok(json!({"at":at,"request_id":new_id(&self.db,"followup")?,"reason":"No open task is linked to this deal.",
            "ops":[{"op":"put","type":"task","id":new_id(&self.db,"task")?,"version":0,
              "fields":{"deal":id,"contact":fields["contact"],"title":format!("Follow up on {title}"),"done":false}}]}))
    }
}

impl Store {
    /// One indexed join for client labels. A label is context, never evidence of an assignment.
    pub fn deal_labels(&self, at:i64) -> Result<std::collections::HashMap<String,(String,String)>,Reject> {
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(false)?;
        check_base(&tx,&json!({"at":at}))?;
        let mut stmt=tx.prepare("SELECT d.id,substr(json_extract(d.body,'$.title'),1,96),
            substr(json_extract(c.body,'$.name'),1,96)
            FROM records d JOIN record_links l ON d.kind=l.kind AND d.id=l.id
            JOIN records c ON c.kind=l.target AND c.id=l.target_id
            WHERE d.kind='deal' AND l.field='contact' AND c.kind='contact'
              AND json_extract(d.body,'$.open')=1 ORDER BY d.id LIMIT 500").map_err(sql)?;
        let labels=stmt.query_map([],|r| Ok((r.get(0)?,(r.get(1)?,r.get(2)?)))).map_err(sql)?
            .collect::<Result<_,_>>().map_err(sql)?;
        Ok(labels)
    }

    pub fn has_record_reviews(&self) -> bool {
        self.record_actor(true).is_ok() && self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM record_reviews WHERE status='pending')",[],|r|r.get(0)
        ).unwrap_or(false)
    }
}
