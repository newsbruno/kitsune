use super::{attention::Finding,J,Store};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Memory{
    pub rows:Vec<J>,
    pub trial:J,
    pub trial_page:Option<usize>,
    pub label_preview:Option<(i64,J,medium_store::records::AppChange)>,
    pub days:u8,
    pub outcomes:super::outcomes::Outcomes,
    pub outcome_page:Option<usize>,
    pub page:Option<usize>,
    pub confirm:Option<i64>,
}

impl Memory{
    pub fn load(&mut self,rows:Vec<J>){
        self.outcomes=super::outcomes::summarize(&rows);
        self.rows=rows;
    }

    pub fn refresh(&mut self,store:&Store){
        match store.decision_history(){
            Ok(rows)=>{
                self.load(rows);
                self.trial=store.guided_trial().unwrap_or_default();
            }
            Err(_)=>*self=Self::default()
        }
    }

    pub fn hint(&self,f:&Finding)->Option<String>{
        let client=f.action["client"].as_str()?.trim();
        let topic=match f.action["action"].as_str()?{
            "assign"=>"Project assignment","remind"=>"Payment reminder",
            _=>f.action["topic"].as_str()?
        };
        let title=f.action["title"].as_str()?.trim();
        let same=|a:&str,b:&str|a.eq_ignore_ascii_case(b) || a.to_lowercase()==b.to_lowercase();
        let mut others=BTreeSet::new();
        let mut latest=None;
        for row in &self.rows{
            if row["topic"]!=topic || !same(row["client"].as_str()?,client){continue}
            let reference=row["reference"].as_str()?;
            let status=match row["result"].as_str(){
                Some("paid")=>"Marked paid",Some("closed")=>"Project closed",
                _=>row["status"].as_str()?
            };
            let date=row["date"].as_str()?.split_whitespace().next()?;
            if same(reference,title){
                return Some(format!("{status}  ·  Saved {date} for this reference"));
            }
            others.insert(reference.to_lowercase());
            latest.get_or_insert((reference,status));
        }
        let (reference,status)=latest?;
        let previous=if others.len()==1{"1 similar case".into()}else{format!("{} similar cases",others.len())};
        Some(format!("{previous} for {client}  ·  Last was {reference}  ·  {status}"))
    }
}

#[test]
fn hints_separate_reference_from_repeated_problem(){
    use serde_json::json;
    let mut f=Finding{rank:1,title:String::new(),evidence:String::new(),impact:String::new(),next:"",sources:String::new(),
        action:json!({"action":"remind","client":"Cedar","title":"INV-4"})};
    let mut memory=Memory::default();
    for (topic,client,title) in [("Payment reminder","Cedar","INV-3"),("Payment reminder","Cedar","INV-2"),
        ("Payment reminder","CEDAR","inv-2"),("Billing check","Cedar","INV-4"),("Payment reminder","Other","INV-4")]{
        memory.rows.push(json!({"topic":topic,"client":client,"reference":title,"status":"Reminder closed","date":"2026-12-14 15:30"}));
    }
    assert_eq!(memory.hint(&f).unwrap(),"2 similar cases for Cedar  ·  Last was INV-3  ·  Reminder closed");
    f.action["title"]=json!("INV-2");
    assert!(memory.hint(&f).unwrap().contains("this reference"));
    f.action["client"]=json!("Unknown");
    assert_eq!(memory.hint(&f),None);
}
