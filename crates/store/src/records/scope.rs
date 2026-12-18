//! A second company check built from ordinary records, links, a view and a watch.
use super::*;

impl Store {
    pub fn enable_hours(&mut self,at:i64)->Result<J,Reject>{
        let ops=json!([
            {"op":"define","type":"time_entry","fields":{"project":{"ref":"project"},"hours":"number"}},
            {"op":"view","name":"project_hours","description":"Compare agreed project hours with approved time entries.",
             "query":{"type":"project","select":["title","client","hours"],"where":{"open":true},
                "include":{"entries":{"type":"time_entry","field":"project"}}}},
            {"op":"watch","name":"scope","view":"project_hours","confirmed":"entries",
                "total":{"field":"hours","limit":"hours"},"reason":"Flag work that exceeds the agreed project hours."}
        ]);
        self.record_write(&json!({"at":at,"request_id":studio::new_id(&self.db,"scope")?,"ops":ops}),false)
    }

    pub fn hours_draft(&self,at:i64,id:&str,hours:u64)->Result<J,Reject>{
        if !(1..=999999).contains(&hours){return Err(invalid("Enter a positive whole number of hours."))}
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(false)?;
        self.may("build")?;
        check_base(&tx,&json!({"at":at}))?;
        let watches=watch::read(&tx)?;
        let watch=&watches["scope"];
        if watch["rule"]["view"]!="project_hours" || watch["rule"]["total"]!=json!({"field":"hours","limit":"hours"}){
            return Err(invalid("Enable project hours first."))
        }
        let row=watch["rows"].as_array().and_then(|rows|rows.iter().find(|r|r["id"]==id && r["type"]=="project"))
            .ok_or_else(||invalid("Refresh the open projects first."))?;
        let title:String=row["fields"]["title"].as_str().unwrap_or("").chars().take(64).collect();
        Ok(json!({"request_id":studio::new_id(&tx,"log")?,"company":workspace::identity(&tx)?,"at":at,
            "reason":format!("Log {hours} h for {title}."),
            "ops":[{"op":"put","type":"time_entry","id":studio::new_id(&tx,"time")?,"version":0,
                "fields":{"project":id,"hours":hours}}]}))
    }
}
