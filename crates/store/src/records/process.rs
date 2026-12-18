//! One user-defined requirement per workflow. Labels are data. Only this compiler
//! can choose operation names, identifiers, field types and relationship keys.
use super::*;
use super::studio::new_id;

#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub key: String,
    pub subject: String,
    pub requirement: String,
}

fn clean(s:&str, size:usize) -> Result<&str,Reject> {
    let s=s.trim();
    if s.is_empty() || s.chars().count()>size || s.chars().any(char::is_control) {
        return Err(invalid(format!("Enter a value between 1 and {size} characters.")))
    }
    Ok(s)
}

impl Process {
    fn child(&self)->String {format!("{}_proof",self.key)}
    pub fn sentence(&self)->String {format!("Each {} needs {}.",self.subject,self.requirement)}
    pub(super) fn definitions(&self)->[J;4] {
        let key=&self.key;
        let child=self.child();
        [
            json!({"op":"define","type":key,"fields":{"title":"text"}}),
            json!({"op":"define","type":child,"fields":{"item":{"ref":key},"reference":"text","active":"bool"}}),
            json!({"op":"view","name":key,"description":self.subject,"query":{
                "type":key,"select":["title"],"include":{"confirmed":{"type":child,"field":"item","where":{"active":true}}}
            }}),
            json!({"op":"watch","name":key,"view":key,"confirmed":"confirmed","reason":self.sentence()}),
        ]
    }

    fn item(&self,db:&Connection,title:&str)->Result<J,Reject>{
        Ok(json!({"op":"put","type":self.key,"id":new_id(db,"item")?,"version":0,
            "fields":{"title":clean(title,64)?}}))
    }
}

impl Store {
    // Read immutable definitions, checking their complete shape before exposing controls.
    pub fn processes(&self, report:&J)->Result<Vec<Process>,Reject>{
        let mut found=Vec::new();
        let Some(entries)=report["watches"].as_object() else{return Err(invalid("Invalid report"))};
        if !entries.keys().any(|k|k.starts_with("flow_")){return Ok(found)}
        let schema=self.record_schema()?;
        if schema["at"]!=report["at"] {return Err(invalid("Refresh the company first."))}
        for (key,w) in entries {
            if !key.starts_with("flow_") || key.len()>48 {continue}
            let view=&schema["views"][key];
            let Some(subject)=view["description"].as_str() else{continue};
            let Some(req)=w["rule"]["reason"].as_str().and_then(|s|s.strip_prefix(&format!("Each {subject} needs "))).and_then(|s|s.strip_suffix('.')) else{continue};
            if clean(subject,24)!=Ok(subject) || clean(req,32)!=Ok(req) {continue}
            let p=Process{key:key.clone(),subject:subject.into(),requirement:req.into()};
            let [item,proof,v,rule]=p.definitions();
            if schema["types"][key]==item["fields"] && schema["types"][p.child()]==proof["fields"]
                && v["query"]==view["query"] && rule==w["rule"] {found.push(p)}
        }
        Ok(found)
    }

    pub fn create_process(&mut self,at:i64,fields:[&str;4])->Result<Process,Reject>{
        let [company,subject,requirement,title]=fields;
        self.save_process_rows(at,company,subject,requirement,&[title.to_owned()],false)
    }

    /// A confirmed snapshot import only adds missing IDs. Existing proofs are never overwritten.
    pub fn track_gaps(&mut self,at:i64,company:&str,subject:&str,requirement:&str,ids:&[String])->Result<Process,Reject>{
        if ids.len()>400{return Err(invalid("Review at most 400 missing items."))}
        self.save_process_rows(at,company,subject,requirement,ids,true)
    }

    fn save_process_rows(&mut self,at:i64,company:&str,subject:&str,requirement:&str,ids:&[String],reuse:bool)->Result<Process,Reject>{
        self.record_actor(true)?;
        let mut unique=std::collections::BTreeSet::new();
        for id in ids {
            if !unique.insert(clean(id,64)?.to_lowercase()){return Err(invalid("Each item needs a unique ID."))}
        }
        let subject=clean(subject,24)?;
        let requirement=clean(requirement,32)?;
        let report=self.record_watch()?;
        if report["at"]!=at {return Err(invalid("Records changed. Refresh first."))}
        let existing=self.processes(&report)?.into_iter().find(|p|p.subject.to_lowercase()==subject.to_lowercase()
            && p.requirement.to_lowercase()==requirement.to_lowercase());
        if reuse && existing.is_none() && ids.len()<2 {
            return Err(invalid("A new workflow needs at least two missing items."))
        }
        if existing.is_some() && !reuse {
            return Err(invalid("This rule already exists. Open Workflows to add an item."))
        }
        let mut ops=Vec::new();
        if at==0 {
            ops.push(json!({"op":"define","type":"organization","fields":{"name":"text","currency":"text"}}));
            ops.push(json!({"op":"put","type":"organization","id":"profile","version":0,"fields":{"name":clean(company,64)?,"currency":"USD"}}));
        }else{
            let org=self.record_query(&json!({"type":"organization","at":at,"where":{"id":"profile"}}))?;
            if org["rows"][0]["fields"]["name"]!=company.trim(){return Err(invalid("Check the company name."))}
        }
        let mut known=std::collections::BTreeSet::new();
        let p=if let Some(p)=existing {
            let rows=report["watches"][&p.key]["rows"].as_array().ok_or_else(||invalid("Refresh the workflow."))?;
            for row in rows{
                known.insert(row["fields"]["title"].as_str().ok_or_else(||invalid("Check the workflow items."))?.trim().to_lowercase());
            }
            if rows.len()+unique.difference(&known).count()>500{return Err(invalid("This would exceed 500 workflow items."))}
            p
        }else{
            let key=new_id(&self.db,"flow")?.replace('.',"_");
            let p=Process{key,subject:subject.into(),requirement:requirement.into()};
            ops.extend(p.definitions());
            p
        };
        for id in ids{
            if !known.contains(&id.trim().to_lowercase()){ops.push(p.item(&self.db,id)?);}
        }
        if ops.is_empty(){return Ok(p)}
        self.record_write(&json!({"request_id":new_id(&self.db,"create")?,"at":at,"ops":ops,"reason":p.sentence()}),false)?;
        Ok(p)
    }

    fn checked_process(&self,at:i64,key:&str)->Result<(Process,J),Reject>{
        let report=self.record_watch()?;
        if report["at"]!=at {return Err(Reject::new("stale_evidence","Refresh before continuing."))}
        let p=self.processes(&report)?.into_iter().find(|p|p.key==key).ok_or_else(||invalid("Unknown workflow"))?;
        if !report["watches"][key]["rows"].is_array(){return Err(invalid("Workflow results unavailable."))}
        Ok((p,report))
    }

    pub fn add_process_item(&mut self,at:i64,key:&str,title:&str)->Result<J,Reject>{
        let (p,report)=self.checked_process(at,key)?;
        if report["watches"][key]["rows"].as_array().unwrap().len()>=500{return Err(invalid("Workflow is full."))}
        self.record_write(&json!({"request_id":new_id(&self.db,"add")?,"at":at,
            "ops":[p.item(&self.db,title)?],"reason":p.sentence()}),false)
    }

    pub fn proof_draft(&self,at:i64,key:&str,id:&str,reference:&str)->Result<J,Reject>{
        let (p,report)=self.checked_process(at,key)?;
        let row=report["watches"][key]["rows"].as_array().unwrap().iter()
            .find(|r|r["id"]==id && r["status"]=="missing").ok_or_else(||invalid("Review the current evidence."))?;
        let title=row["fields"]["title"].as_str().ok_or_else(||invalid("Missing item title"))?;
        Ok(json!({"request_id":new_id(&self.db,"link")?,"at":at,
            "reason":format!("{} / {title} needs {}",p.subject,p.requirement),
            "ops":[{"op":"put","type":p.child(),"id":new_id(&self.db,"proof")?,"version":0,
                "fields":{"item":id,"reference":clean(reference,64)?,"active":true}}]}))
    }
}

#[cfg(test)]
#[test]
fn gap_batches_are_atomic_and_idempotent(){
    let mut db=Store::memory(None).unwrap();
    let mut ids=vec!["001".to_owned(),"002".to_owned()];
    assert!(db.track_gaps(0,"Studio","Repair ID","Report",&ids[..1]).is_err());
    assert!(db.track_gaps(0,"Studio","Repair ID","Report",&["a".into()," A ".into()]).is_err());
    assert_eq!(db.record_cursor().unwrap(),0);
    let p=db.track_gaps(0,"Studio","Repair ID","Report",&ids).unwrap();
    let at=db.record_cursor().unwrap();
    assert!(db.track_gaps(0,"Studio","Repair ID","Report",&ids).is_err());
    assert!(db.track_gaps(at,"Other","Repair ID","Report",&ids).is_err());
    assert_eq!(db.track_gaps(at,"Studio","Repair ID","Report",&ids).unwrap(),p);
    assert_eq!(db.record_cursor().unwrap(),at);
    ids.push("003".into());
    db.track_gaps(at,"Studio","Repair ID","Report",&ids[2..]).unwrap();
    let after=db.record_cursor().unwrap();
    assert_eq!(db.track_gaps(after,"Studio","Repair ID","Report",&[]).unwrap(),p);
    assert_eq!(db.record_cursor().unwrap(),after);
    let report=db.record_watch().unwrap();
    assert_eq!(report["watches"][&p.key]["rows"].as_array().unwrap().len(),3);
}
