//! Choices in the desktop guide become ordinary typed records, views and watches.
//! No model output is accepted as a schema, operation, or approval.
use super::*;
use super::studio::new_id;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Area {
    #[default]
    Sales,
    Projects,
    Invoices,
}

impl Area {
    pub const ALL: [Self; 3] = [Self::Sales, Self::Projects, Self::Invoices];

    pub fn label(self) -> &'static str {
        match self { Self::Sales => "Sales", Self::Projects => "Projects", Self::Invoices => "Invoices" }
    }

    pub fn key(self) -> &'static str {
        match self { Self::Sales => "follow_up", Self::Projects => "staffing", Self::Invoices => "collections" }
    }

    pub fn kind(self) -> &'static str {
        match self { Self::Sales => "deal", Self::Projects => "project", Self::Invoices => "invoice" }
    }

    pub fn reason(self) -> &'static str {
        match self {
            Self::Sales => "Only an open task naming the deal counts as a next step.",
            Self::Projects => "Each open project needs an active assignment to a named owner.",
            Self::Invoices => "Each unpaid invoice needs an open reminder. Nothing is sent to the client.",
        }
    }

    fn child(self) -> &'static str {
        match self { Self::Sales => "task", Self::Projects => "assignment", Self::Invoices => "reminder" }
    }

    pub(super) fn definitions(self) -> Vec<J> {
        if self == Self::Sales {
            let template:J=serde_json::from_str(include_str!("../../../../demo/studio-records.json")).unwrap();
            let mut ops:Vec<_>=template["ops"].as_array().unwrap().iter()
                .filter(|op|op["op"]=="define" || op["op"]=="view").cloned().collect();
            ops.push(serde_json::from_str(include_str!("../../../../demo/studio-watch.json")).unwrap());
            return ops;
        }
        let (quantity, detail) = if self == Self::Projects { ("hours","owner") } else { ("cents","title") };
        vec![
            json!({"op":"define","type":self.kind(),"fields":{"title":"text","client":"text","open":"bool",(quantity):"number"}}),
            json!({"op":"define","type":self.child(),"fields":{(self.kind()):{"ref":self.kind()},(detail):"text","active":"bool"}}),
            json!({"op":"view","name":self.key(),"description":self.reason(),"query":{
                "type":self.kind(),"where":{"open":true},"select":["title","client",quantity],
                "include":{"confirmed":{"type":self.child(),"field":self.kind(),"where":{"active":true}}}
            }}),
            json!({"op":"watch","name":self.key(),"view":self.key(),"confirmed":"confirmed","reason":self.reason()}),
        ]
    }
}

impl Store {
    pub fn assignment_names(&self, at:i64) -> Result<std::collections::HashMap<String,String>,Reject> {
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(false)?;
        check_base(&tx,&json!({"at":at}))?;
        let mut stmt=tx.prepare("SELECT id,substr(json_extract(body,'$.owner'),1,64)
            FROM records WHERE kind='assignment' AND json_extract(body,'$.active')=1
            ORDER BY id LIMIT 500").map_err(sql)?;
        let names=stmt.query_map([],|r| Ok((r.get(0)?,r.get(1)?))).map_err(sql)?
            .collect::<Result<_,_>>().map_err(sql)?;
        Ok(names)
    }

    /// Install only the selected workflow, atomically with its first item.
    pub fn save_work(&mut self, at:i64, area:Area, input:[&str;4]) -> Result<J,Reject> {
        let [company,client,title,quantity]=input.map(str::trim);
        let valid=|s:&str| !s.is_empty() && s.chars().count()<=64 && !s.chars().any(char::is_control);
        if !valid(client) || !valid(title) || (at==0 && !valid(company)) {
            return Err(invalid("Enter names of 1 to 64 characters."));
        }
        let amount=quantity.parse::<u64>().ok().filter(|v|*v>0 && *v<=999_999_999)
            .ok_or_else(||invalid("Enter a positive whole number up to 999999999."))?;
        let schema=self.record_schema()?;
        if schema["at"]!=at { return Err(Reject::new("stale_evidence","Records changed. Refresh and review the new data.")) }
        let mut ops=vec![];
        if at==0 {
            ops.push(json!({"op":"define","type":"organization","fields":{"name":"text","currency":"text"}}));
            ops.push(json!({"op":"put","type":"organization","id":"profile","version":0,"fields":{"name":company,"currency":"USD"}}));
        } else {
            let profile=self.record_query(&json!({"at":at,"type":"organization","where":{"id":"profile"}}))?;
            if profile["rows"][0]["fields"]["currency"]!="USD" {return Err(invalid("Unknown workspace format"))}
        }
        if schema["types"].get(area.kind()).is_none() {
            ops.extend(area.definitions());
        } else if self.record_watch()?["watches"][area.key()]["rule"]["confirmed"]!="confirmed" {
            return Err(invalid("An existing type has a different workflow. No changes were made."));
        }
        let fields=match area {
            Area::Sales => {
                // Equal display names are not proof that two contacts are the same person.
                let contact=new_id(&self.db,"contact")?;
                ops.push(json!({"op":"put","type":"contact","id":contact,"version":0,"fields":{"name":client}}));
                json!({"title":title,"contact":contact,"stage":"proposal","open":true,"cents":amount*100})
            }
            Area::Projects => json!({"title":title,"client":client,"open":true,"hours":amount}),
            Area::Invoices => json!({"title":title,"client":client,"open":true,"cents":amount*100}),
        };
        ops.push(json!({"op":"put","type":area.kind(),"id":new_id(&self.db,area.kind())?,"version":0,"fields":fields}));
        self.record_write(&json!({"request_id":new_id(&self.db,"add")?,"at":at,"ops":ops,
            "reason":format!("A person confirmed a new {} in the company guide.",area.kind())}),false)
    }

    pub fn work_draft(&self, area:Area, id:&str, at:i64, owner:&str) -> Result<J,Reject> {
        if area==Area::Sales { return self.follow_up_draft(id,at) }
        let report=self.record_watch()?;
        if report["at"]!=at { return Err(Reject::new("stale_evidence","Refresh the workspace before continuing.")) }
        let row=report["watches"][area.key()]["rows"].as_array()
            .and_then(|v|v.iter().find(|r|r["type"]==area.kind() && r["id"]==id))
            .ok_or_else(||invalid("Item not found"))?;
        if row["status"]!="missing" {return Err(invalid("Review the existing evidence first."))}
        let fields=if area==Area::Projects {
            let name=owner.trim();
            if name.is_empty() || name.chars().count()>64 || name.chars().any(char::is_control){
                return Err(invalid("Enter a project owner."))
            }
            json!({"project":id,"owner":name,"active":true})
        } else {
            let title=row["fields"]["title"].as_str().ok_or_else(||invalid("Missing invoice number"))?;
            json!({"invoice":id,"title":format!("Check payment for {title}"),"active":true})
        };
        Ok(json!({"at":at,"request_id":new_id(&self.db,"guide")?,"reason":area.reason(),
            "ops":[{"op":"put","type":area.child(),"id":new_id(&self.db,area.child())?,"version":0,"fields":fields}]}))
    }
}
