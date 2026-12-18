// One owner-approved checklist per company. Time and results are local to this database.
use super::*;

pub(super) const INIT:&str="
CREATE TABLE IF NOT EXISTS guided_trial(
 slot INTEGER PRIMARY KEY CHECK(slot=1), token TEXT NOT NULL, client TEXT NOT NULL,
 topic TEXT NOT NULL, deadline INTEGER NOT NULL, state TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS guided_cases(
 reference TEXT PRIMARY KEY, decision INTEGER UNIQUE NOT NULL, prior INTEGER NOT NULL, observed INTEGER NOT NULL);";

fn step(topic:&str)->&'static str{
    match topic{
        "Payment reminder"=>"I checked receipts and the outstanding balance.",
        "Project assignment"=>"I confirmed the owner and the delivery deadline.",
        "Billing check"=>"I checked the billing schedule and other invoice sources.",
        "Invoice mismatch"=>"I compared the client, order ID and invoice amount.",
        _=>"I checked the available evidence and what is still missing."
    }
}

pub(super) fn current(db:&Connection)->Result<J,Reject>{
    db.query_row("SELECT token,client,topic,strftime('%Y-%m-%d %H:%M',deadline,'unixepoch','localtime'),
            CASE WHEN state='active' AND deadline<=unixepoch() THEN 'review' ELSE state END,
            coalesce(sum(prior),0),coalesce(sum(prior*observed),0),count(*)-coalesce(sum(prior),0),
            coalesce(sum((1-prior)*observed),0)
        FROM guided_trial CROSS JOIN guided_cases WHERE slot=1 GROUP BY token",[],|r|{
        let topic:String=r.get(2)?;
        Ok(json!({"token":r.get::<_,String>(0)?,"client":r.get::<_,String>(1)?,"topic":topic,"step":step(&topic),
            "end":r.get::<_,String>(3)?,"state":r.get::<_,String>(4)?,
            "before":r.get::<_,i64>(5)?,"prior_hits":r.get::<_,i64>(6)?,
            "cases":r.get::<_,i64>(7)?,"hits":r.get::<_,i64>(8)?}))
    }).optional().map_err(sql).map(|v|v.unwrap_or(J::Null))
}

fn same(t:&J,m:&J)->bool{
    matches!(t["state"].as_str(),Some("active"|"kept")) && t["topic"]==m["topic"] &&
        t["client"].as_str().unwrap_or("").to_lowercase()==m["client"].as_str().unwrap_or("").trim().to_lowercase()
}

pub(super) fn attach(db:&Connection,plan:&mut J)->Result<(),Reject>{
    let t=current(db)?;
    if same(&t,&plan["memory"]){
        plan["check"]=json!({"token":t["token"],"step":t["step"],"state":t["state"]});
    }
    Ok(())
}

pub(super) fn enroll(db:&Connection,seq:i64,plan:&J)->Result<(),Reject>{
    let t=current(db)?;
    let m=&plan["memory"];
    if !same(&t,m){
        if !plan["check"].is_null(){return Err(invalid("The checklist changed. Review this action again."))}
        return Ok(())
    }
    if plan["check"]["token"]!=t["token"] || plan["check"]["state"]!=t["state"] || plan["checked"]!=true{
        return Err(invalid("Review and confirm the current checklist first."))
    }
    if t["state"]=="active" && t["cases"].as_i64().unwrap_or(0)<100{
        let reference=m["reference"].as_str().unwrap_or("").trim().to_lowercase();
        db.execute("INSERT OR IGNORE INTO guided_cases VALUES(?,?,0,0)",params![reference,seq]).map_err(sql)?;
    }
    Ok(())
}

pub(super) fn observe(db:&Connection)->Result<(),Reject>{
    // Preserve the initial baseline and freeze the last observed counts at expiry.
    db.execute("UPDATE guided_cases SET observed=EXISTS(
        SELECT 1 FROM decision_results r WHERE r.decision=guided_cases.decision)
        WHERE prior=0 AND EXISTS(SELECT 1 FROM guided_trial WHERE state='active' AND deadline>unixepoch())
        AND decision IN (SELECT seq FROM decision_memory)",[]).map_err(sql)?;
    Ok(())
}

pub(super) fn clear(db:&Connection)->Result<(),Reject>{
    db.execute_batch("DELETE FROM guided_cases; DELETE FROM guided_trial;").map_err(sql)
}

impl Store{
    pub fn trial_step(topic:&str)->&'static str{step(topic)}
    pub fn guided_trial(&self)->Result<J,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(true)?;
        current(&tx)
    }

    pub fn start_guided_trial(&self,client:&str,topic:&str,days:u8,expected:&[J])->Result<J,Reject>{
        if !matches!(days,7|14|30){return Err(invalid("Choose 7, 14 or 30 days."))}
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        self.record_actor(true)?;
        if !current(&tx)?.is_null(){return Err(invalid("Finish the current trial first."))}
        let rows=self.history_in(&tx)?;
        if rows!=expected{return Err(invalid("History changed. Review the latest counts."))}
        let mut seen=BTreeSet::new();
        for row in rows.iter().filter(|r|r["topic"]==topic &&
            r["client"].as_str().unwrap_or("").trim().to_lowercase()==client.to_lowercase()){
            let reference=row["reference"].as_str().unwrap_or("").trim().to_lowercase();
            if !seen.insert(reference.clone()){continue}
            db_insert_case(&tx,&reference,row)?;
        }
        if seen.len()<2{return Err(invalid("Two distinct cases are required."))}
        let token=studio::new_id(&tx,"trial")?;
        tx.execute("INSERT INTO guided_trial VALUES(1,?,?,?,unixepoch()+?*86400,'active')",
            params![token,client,topic,days]).map_err(sql)?;
        let result=current(&tx)?;
        tx.commit().map_err(sql)?;
        Ok(result)
    }

    pub fn change_guided_trial(&self,expected:&J,action:&str)->Result<J,Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        self.record_actor(true)?;
        let t=current(&tx)?;
        if t.is_null() || t!=*expected{return Err(invalid("Trial changed. Check its latest results."))}
        match (t["state"].as_str(),action){
            (Some("active"),"end")=>{tx.execute("UPDATE guided_trial SET deadline=unixepoch(),state='review'",[]).map_err(sql)?;}
            (Some("review"),"keep") if t["cases"].as_u64().unwrap_or(0)>0=>{
                tx.execute("UPDATE guided_trial SET state='kept'",[]).map_err(sql)?;
            }
            (Some("review"|"kept"),"remove")=>{
                if t["state"]=="kept" && AppChange::preview(&self.read()?.1,&t).is_some_and(|p|p.undo){
                    return Err(invalid("Undo the app change before removing this checklist."))
                }
                clear(&tx)?
            },
            _=>return Err(invalid("This action is unavailable for the current trial."))
        }
        let result=current(&tx)?;
        tx.commit().map_err(sql)?;
        Ok(result)
    }
}

fn db_insert_case(db:&Connection,reference:&str,row:&J)->Result<(),Reject>{
    db.execute("INSERT INTO guided_cases VALUES(?,?,1,?)",
        params![reference,row["seq"].as_i64(),row["result"].is_string()]).map_err(sql)?;
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    fn plan(db:&Store,n:u8)->J{
        db.resolution_plan(&json!({"action":"remind","company":"Test","client":"Cedar","title":format!("INV-{n}"),
            "at":db.record_cursor().unwrap(),"cents":100})).unwrap()
    }
    fn pay(db:&mut Store,p:&J){
        let q=db.live_plan(&json!({"step":"pay","at":db.record_cursor().unwrap(),"id":p["target"]["fields"]["invoice"]})).unwrap();
        db.record_write(&q["request"],false).unwrap();
    }
    #[test]
    fn checklist_and_measurement_are_bound_to_approved_window(){
        let mut db=Store::memory(None).unwrap();
        let first=plan(&db,1);
        db.confirm_resolution(&first).unwrap();
        let stale=db.decision_history().unwrap();
        db.confirm_resolution(&plan(&db,2)).unwrap();
        let old_plan=plan(&db,3);
        assert!(db.start_guided_trial("Cedar","Payment reminder",7,&stale).is_err());
        let rows=db.decision_history().unwrap();
        let active=db.start_guided_trial("Cedar","Payment reminder",7,&rows).unwrap();
        assert_eq!(active["before"],2);
        assert!(db.confirm_resolution(&old_plan).is_err());
        assert_eq!(db.record_cursor().unwrap(),2);
        pay(&mut db,&first);
        let mut third=plan(&db,3);
        assert!(third["check"].is_object());
        assert!(db.confirm_resolution(&third).is_err());
        third["checked"]=json!(true);
        db.confirm_resolution(&third).unwrap();
        pay(&mut db,&third);
        let latest=db.guided_trial().unwrap();
        assert_eq!(latest["prior_hits"],0);
        assert_eq!(latest["cases"],1);
        assert_eq!(latest["hits"],1);
        assert!(db.change_guided_trial(&active,"end").is_err());
        let review=db.change_guided_trial(&latest,"end").unwrap();
        assert!(plan(&db,4)["check"].is_null());
        let kept=db.change_guided_trial(&review,"keep").unwrap();
        assert_eq!(plan(&db,4)["check"]["state"],"kept");
        assert!(db.clear_decision_history(9).is_err());
        db.change_guided_trial(&kept,"remove").unwrap();
        assert!(db.guided_trial().unwrap().is_null());
        assert!(plan(&db,4)["check"].is_null());
    }
    #[test]
    fn expiry_stops_enrollment_and_freezes_counts(){
        let mut db=Store::memory(None).unwrap();
        for n in 1..=2{db.confirm_resolution(&plan(&db,n)).unwrap();}
        let rows=db.decision_history().unwrap();
        db.start_guided_trial("Cedar","Payment reminder",14,&rows).unwrap();
        let mut third=plan(&db,3);
        third["checked"]=json!(true);
        db.confirm_resolution(&third).unwrap();
        db.db.execute("UPDATE guided_trial SET deadline=unixepoch()-1",[]).unwrap();
        pay(&mut db,&third);
        let t=db.guided_trial().unwrap();
        assert_eq!(t["state"],"review");
        assert_eq!(t["hits"],0);
        assert!(plan(&db,4)["check"].is_null());
    }
}

// Only these local rules can generate a builder patch. Names are literal data.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum AppRule { Receipt, Billing, Order }

impl AppRule {
    pub fn for_trial(t:&J)->Option<Self>{
        if t["state"]!="kept" || t["client"].as_str()?.trim().is_empty(){return None}
        match t["topic"].as_str()?{
            "Payment reminder"=>Some(Self::Receipt),
            "Billing check"=>Some(Self::Billing),
            "Invoice mismatch"=>Some(Self::Order),
            _=>None
        }
    }
    pub fn sales(self)->bool{self==Self::Billing}
    pub fn space(self)->&'static str{if self.sales(){"company_pipeline"}else{"company_invoices"}}
    pub fn title(self)->&'static str{if self.sales(){"Company sales"}else{"Company invoices"}}
    pub fn before(self)->&'static str{if self.sales(){"Won"}else{"Unpaid"}}
    pub fn after(self)->&'static str{match self{
        Self::Billing=>"Won · Check billing",Self::Receipt=>"Check receipt",Self::Order=>"Check order ID"
    }}
    fn matches(self,row:J,client:&str)->J{
        json!(["and",["eq",["get",row,3],if self.sales(){2}else{0}],
            ["eq",["lower",["trim",["get",row,0]]],client]])
    }
    fn label(self,client:&str)->J{
        json!(["if",self.matches(json!(["item"]),client),self.after(),Store::company_status(self.sales())])
    }
    fn count(self,client:&str)->J{
        json!(["cat",self.after(),"  ·  ",["len",["filter",["@","entries","value"],"entry",
            self.matches(json!(["var","entry"]),client)]]," matching rows  ·  Review before acting."])
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct AppChange {
    pub rule:AppRule, pub undo:bool, pub status:bool, pub count:bool
}
impl AppChange{
    pub fn preview(world:&medium_kernel::World,t:&J)->Option<Self>{
        let rule=AppRule::for_trial(t)?;
        let n=world.spaces.get(rule.space())?;
        let client=t["client"].as_str()?.trim().to_lowercase();
        let status=n["status"]["text"]==rule.label(&client);
        let count=n["tip"]["text"]==rule.count(&client);
        // Undo only expressions we still own, even after a partial manual edit.
        if status || count{return Some(Self{rule,undo:true,status,count})}
        let sales=rule.sales();
        if n["status"]["kind"]!="text" || n["status"]["in"]!="row" ||
            n["status"]["text"]!=Store::company_status(sales) || !n["status"]["action"].is_null() ||
            n["company_rows"]["source"]!=if sales{"records.kit_sales"}else{"records.kit_invoices"} ||
            (sales && n["company_clients"]["source"]!="records.kit_clients") ||
            n["row"]["each"]!=json!(["@","entries","value"]) ||
            n["entries"]["value"]!=Store::company_entries(sales){return None}
        let count=n["tip"]["kind"]=="text" && n["tip"]["text"]==Store::COMPANY_TIP;
        Some(Self{rule,undo:false,status:true,count})
    }
}

impl Store{
    pub const COMPANY_TIP:&'static str="Live company records  ·  Review changes before saving. Nothing is sent.";
    pub fn company_status(sales:bool)->J{
        let stages=if sales{json!(["list","New","Contacted","Won","Lost"])}else{json!(["list","Unpaid","Reminder","Paid"])};
        json!(["get",stages,["get",["item"],3]])
    }
    pub fn company_entries(sales:bool)->J{
        let item=|i:u8|json!(["get",["var","r"],i]);
        let (client,stage)=if sales{
            (json!(["get",["get",["filter",["@","company_clients","value"],"c",["eq",["get",["var","c"],0],item(2)]],0],1]),
            json!(["if",["eq",item(4),"won"],2,["if",item(5),["if",["eq",item(4),"negotiating"],1,0],3]]))
        }else{
            (item(2),json!(["if",item(4),["if",["gt",["len",item(5)],0],1,0],2]))
        };
        json!(["map",["@","company_rows","value"],"r",["list",client,item(1),["/",item(3),100],stage,item(0)]])
    }
    pub fn change_trial_app(&mut self,base:i64,t:&J,change:AppChange)->Result<(),Reject>{
        self.record_actor(true)?;
        self.may("change")?;
        let rule=change.rule;
        let client=t["client"].as_str().unwrap_or_default().trim().to_lowercase();
        let patch=|id:&str,text:J|json!({"op":"patch","space":rule.space(),"id":id,"fields":{"text":text}});
        let mut ops=vec![];
        if change.status{ops.push(patch("status",if change.undo{Self::company_status(rule.sales())}else{rule.label(&client)}));}
        if change.count{ops.push(patch("tip",if change.undo{json!(Self::COMPANY_TIP)}else{rule.count(&client)}));}
        let request=json!({"author":crate::HUMAN,"base":base,
            "note":format!("{} {} in {}",if change.undo{"Remove"}else{"Show"},rule.after(),rule.title()),"ops":ops});
        self.commit_checked(&request,false,|db,rev,world|{
            if rev!=base || current(db)?!=*t || AppChange::preview(world,t)!=Some(change){
                return Err(invalid("The app or checklist changed. Open a fresh preview."))
            }
            Ok(())
        })?;
        Ok(())
    }
}
#[test]
fn projected_receipt_label_only_matches_unreminded_unpaid_client(){
    let nodes=json!({
        "company_rows":{"kind":"state","value":["list",
            ["list","a","INV-1"," CEDAR ",100,true,["list"]],
            ["list","b","INV-2","Cedar",100,true,["list","reminder"]],
            ["list","c","INV-3","Cedar",100,false,["list"]],
            ["list","d","INV-4","Juniper",100,true,["list"]]]},
        "entries":{"kind":"state","value":Store::company_entries(false)},
        "row":{"kind":"group","each":["@","entries","value"],"layout":"column"},
        "status":{"kind":"text","in":"row","text":AppRule::Receipt.label("cedar")}
    });
    let p=medium_kernel::project(nodes.as_object().unwrap(),&Default::default(),0.).unwrap();
    for (i,want) in ["Check receipt","Reminder","Paid","Unpaid"].iter().enumerate(){
        assert_eq!(p.get(&format!("status.{i}"),"text").unwrap().text(),*want);
    }
}

#[test]
fn billing_projection_tracks_won_deals_without_assuming_payment_state(){
    let rule=AppRule::Billing;
    let mut n=json!({
        "company_clients":{"kind":"state","value":["list",["list","1"," CEDAR "],["list","2","Other"]]},
        "company_rows":{"kind":"state","value":["list",
            ["list","a","Already billed","1",100,"won",false],
            ["list","b","Open","1",100,"new",true],
            ["list","c","Other customer","2",100,"won",false],
            ["list","d","Lost","1",100,"lost",false]]},
        "entries":{"kind":"state","value":Store::company_entries(true)},
        "row":{"kind":"group","each":["@","entries","value"],"layout":"column"},
        "status":{"kind":"text","in":"row","text":rule.label("cedar")},
        "tip":{"kind":"text","text":rule.count("cedar")}
    });
    let project=|n:&J|medium_kernel::project(n.as_object().unwrap(),&Default::default(),0.).unwrap();
    let p=project(&n);
    for (i,want) in ["Won · Check billing","New","Won","Lost"].iter().enumerate(){
        assert_eq!(p.get(&format!("status.{i}"),"text").unwrap().text(),*want);
    }
    assert!(p.get("tip","text").unwrap().text().contains("1 matching"));
    n["company_rows"]["value"][2][5]=json!("won");
    assert!(project(&n).get("tip","text").unwrap().text().contains("2 matching"));
}

#[test]
fn order_rule_protects_custom_status_and_can_restore_only_the_count(){
    let mut w=medium_kernel::World::empty();
    let t=json!({"state":"kept","topic":"Invoice mismatch","client":"Cedar"});
    let rule=AppRule::for_trial(&t).unwrap();
    assert_eq!(rule,AppRule::Order);
    w.spaces.insert(rule.space().into(),json!({
        "status":{"text":"Custom"},"tip":{"text":rule.count("cedar")}
    }));
    assert_eq!(AppChange::preview(&w,&t),Some(AppChange{rule,undo:true,status:false,count:true}));
    w.spaces.get_mut(rule.space()).unwrap()["tip"]["text"]=json!("Custom tip");
    assert!(AppChange::preview(&w,&t).is_none());
}
