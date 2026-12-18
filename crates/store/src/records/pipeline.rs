//! The desktop and agent share the same IDs, evidence and transition planner.
//! Planning never commits. The owner's confirmation rechecks the exact cursor.
use super::*;
#[path="cross_checks.rs"] mod cross_checks;
use studio::new_id;
use std::collections::BTreeMap;

fn text(v:&J)->Result<&str,Reject>{
    v.as_str().map(str::trim).filter(|s| !s.is_empty() && s.chars().count()<=64 &&
        !s.chars().any(char::is_control)).ok_or_else(||invalid("Enter 1–64 characters without line breaks."))
}
fn cents(v:&J)->Result<i64,Reject>{
    let x=v.as_f64().unwrap_or(0.)*100.;
    if !(1.0..=99_999_999_999.).contains(&x) || (x-x.round()).abs()>0.00002 {
        return Err(invalid("Use positive USD amounts with up to two decimal places."))
    }
    Ok(x.round() as i64)
}
fn put(kind:&str,id:&str,version:i64,body:J)->J{
    json!({"op":"put","type":kind,"id":id,"version":version,"fields":body})
}
fn patch(row:&J,changes:J)->J{
    let mut fields=row["fields"].clone();
    for (k,v) in changes.as_object().unwrap(){fields[k]=v.clone();}
    put(row["type"].as_str().unwrap(),row["id"].as_str().unwrap(),row["version"].as_i64().unwrap(),fields)
}
fn payment(rows:&Rows,r:&J,ops:&mut Vec<J>)->Result<usize,Reject>{
    if r["fields"]["open"]!=true{return Err(invalid("Already paid."))}
    ops.push(patch(r,json!({"open":false})));
    let start=ops.len();
    for m in values(rows,"reminder").filter(|m|m["fields"]["invoice"]==r["id"] && m["fields"]["active"]==true){
        ops.push(patch(m,json!({"active":false})));
    }
    Ok(ops.len()-start)
}
fn views()->Vec<J>{
    vec![
        json!({"op":"view","name":"kit_sales","description":"All deals, including closed deals. Join contact to kit_clients by ID.","query":{"type":"deal","select":["title","contact","cents","stage","open"]}}),
        json!({"op":"view","name":"kit_clients","description":"Contact names by ID.","query":{"type":"contact","select":["name"]}}),
        json!({"op":"view","name":"kit_invoices","description":"Invoices and outstanding reminder IDs.","query":{"type":"invoice","select":["title","client","cents","open"],"include":{"reminders":{"type":"reminder","field":"invoice","where":{"active":true}}}}}),
        json!({"op":"view","name":"kit_delivery","description":"Deal to project to invoice, with delivery evidence.","query":{"type":"handoff","select":["deal","project","receipt","invoice"]}})
    ]
}
type Rows=BTreeMap<String,BTreeMap<String,J>>;
fn snapshot(db:&Connection)->Result<Rows,Reject>{
    let mut rows=Rows::new();
    let mut q=db.prepare("SELECT kind,id,version,body FROM records WHERE kind IN
        ('organization','contact','deal','task','project','assignment','handoff','invoice','reminder')
        ORDER BY kind,id LIMIT 2001").map_err(sql)?;
    let mut iter=q.query([]).map_err(sql)?;
    let mut count=0;
    while let Some(r)=iter.next().map_err(sql)?{
        count+=1;
        let k:String=r.get(0).map_err(sql)?;
        let id:String=r.get(1).map_err(sql)?;
        let version:i64=r.get(2).map_err(sql)?;
        let fields=decode(r.get(3).map_err(sql)?)?;
        let group=rows.entry(k.clone()).or_default();
        if count>2000 || (matches!(k.as_str(),"invoice"|"deal"|"contact"|"handoff") && group.len()>=100) {
            return Err(invalid("Live apps support 100 rows per view. Use a filtered company query."));
        }
        group.insert(id.clone(),json!({"id":id,"type":k,"version":version,"fields":fields}));
    }
    Ok(rows)
}
fn values<'a>(rows:&'a Rows,k:&str)->impl Iterator<Item=&'a J>{
    rows.get(k).into_iter().flat_map(|m|m.values())
}
fn lookup<'a>(rows:&'a Rows,k:&str,id:&J)->Result<&'a J,Reject>{
    rows.get(k).and_then(|m|m.get(id.as_str()?)).ok_or_else(||invalid("Missing linked record. Refresh the board."))
}
fn client<'a>(rows:&'a Rows,r:&'a J)->Result<&'a str,Reject>{
    let f=&r["fields"];
    if r["type"]=="deal"{text(&lookup(rows,"contact",&f["contact"])?["fields"]["name"])}else{text(&f["client"])}
}
fn profile(rows:&Rows)->Result<Option<&str>,Reject>{
    let Some(org)=rows.get("organization").and_then(|m|m.get("profile")) else{return Ok(None)};
    if org["fields"]["currency"]!="USD"{return Err(invalid("This workflow uses USD."))}
    Ok(Some(text(&org["fields"]["name"])?))
}
fn install(db:&Connection,rows:&Rows,company:&J,ops:&mut Vec<J>)->Result<(),Reject>{
    if profile(rows)?.is_none(){
        if fields(db,"organization").is_err(){
            ops.push(json!({"op":"define","type":"organization","fields":{"name":"text","currency":"text"}}));
        }
        ops.push(put("organization","profile",0,json!({"name":text(company)?,"currency":"USD"})));
    }
    for a in Area::ALL{
        for op in a.definitions(){
            match op["op"].as_str(){
                Some("define")=>match fields(db,op["type"].as_str().unwrap()){
                    Ok(f) if f==op["fields"]=>continue,
                    Ok(_)=>return Err(invalid("An existing workflow has different fields.")),
                    Err(e) if e.code=="unknown_type"=>{},
                    Err(e)=>return Err(e)
                },
                Some("view")=>match views::load(db,op["name"].as_str().unwrap()){
                    Ok(q) if q==op["query"]=>continue,
                    Ok(_)=>return Err(invalid("An existing view has a different query.")),
                    Err(e) if e.code=="unknown_view"=>{},
                    Err(e)=>return Err(e)
                },
                Some("watch") if db.query_row("SELECT EXISTS(SELECT 1 FROM record_watches WHERE name=?1)",
                    [op["name"].as_str().unwrap()],|r|r.get::<_,bool>(0)).map_err(sql)?=>continue,
                _=>{}
            }
            ops.push(op);
        }
    }
    let schema=json!({"deal":{"ref":"deal"},"project":{"ref":"project"},"receipt":"text","invoice":{"ref":"invoice","optional":true}});
    match fields(db,"handoff"){
        Ok(f) if f==schema=>{},
        Ok(_)=>return Err(invalid("Existing handoff type is incompatible.")),
        Err(e) if e.code=="unknown_type"=>ops.push(json!({"op":"define","type":"handoff","fields":schema})),
        Err(e)=>return Err(e)
    }
    for v in views(){
        match views::load(db,v["name"].as_str().unwrap()){
            Ok(q) if q==v["query"]=>{},
            Ok(_)=>return Err(invalid("A saved view has different columns.")),
            Err(e) if e.code=="unknown_view"=>ops.push(v),
            Err(e)=>return Err(e)
        }
    }
    Ok(())
}

impl Store{
    pub fn live_board(&self)->Result<J,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(false)?;
        let rows=snapshot(&tx)?;
        self.board_from_snapshot(&tx,&rows)
    }

    fn board_from_snapshot(&self,tx:&Connection,rows:&Rows)->Result<J,Reject>{
        let mut board=json!({"owner":self.may("manage").is_ok(),"builder":self.may("build").is_ok(),"at":sequence(tx)?,"company":profile(rows)?,"sales":[],"invoices":[],"ready":false});
        board["ready"]=json!(views().iter().all(|v|views::load(tx,v["name"].as_str().unwrap()).ok().as_ref()==Some(&v["query"])));
        for kind in ["deal","invoice"]{
            for r in values(rows,kind){
                let f=&r["fields"];
                let mut row=json!({"id":r["id"],"title":text(&f["title"])?,"client":client(rows,r)?,"cents":f["cents"],"step":"","detail":""});
                if kind=="deal"{
                    if let Some(h)=values(rows,"handoff").find(|h|h["fields"]["deal"]==r["id"]){
                        let link=&h["fields"];
                        let project=lookup(rows,"project",&link["project"])?;
                        let assigned=values(rows,"assignment").find(|a|a["fields"]["project"]==link["project"] && a["fields"]["active"]==true);
                        row["project"]=link["project"].clone();
                        row["owner"]=assigned.map(|a|a["fields"]["owner"].clone()).unwrap_or(J::Null);
                        if link["invoice"].is_null(){
                            row["detail"]=json!(format!("{} · {} hours",row["owner"].as_str().unwrap_or("Unassigned"),project["fields"]["hours"]));
                            row["step"]=json!("deliver");
                        }else{
                            let invoice=lookup(rows,"invoice",&link["invoice"])?;
                            row["invoice"]=link["invoice"].clone();
                            row["receipt"]=link["receipt"].clone();
                            row["detail"]=json!(format!("{} · {}",text(&invoice["fields"]["title"])?,if invoice["fields"]["open"]==true{"Invoiced"}else{"Paid"}));
                        }
                    }else if f["open"]==true || f["stage"]=="won"{
                        row["detail"]=f["stage"].clone();
                        row["step"]=json!("win");
                    }else{row["detail"]=json!("Closed");}
                    board["sales"].as_array_mut().unwrap().push(row);
                }else{
                    let active=values(rows,"reminder").any(|m|m["fields"]["invoice"]==r["id"] && m["fields"]["active"]==true);
                    if f["open"]==true{row["step"]=json!("pay");}
                    row["detail"]=json!(if f["open"]!=true{"Paid"}else if active{"Reminder saved"}else{"Outstanding"});
                    board["invoices"].as_array_mut().unwrap().push(row);
                }
            }
        }
        cross_checks::attach(&mut board,rows)?;
        Ok(board)
    }

    /// Accepted input is a command with typed arguments, never executable scene data.
    pub fn live_plan(&self,input:&J)->Result<J,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(false)?;
        self.may("build")?;
        check_base(&tx,input)?;
        let rows=snapshot(&tx)?;
        let mut ops=vec![];
        let mut summary=vec![];
        install(&tx,&rows,&input["company"],&mut ops)?;
        let setup=!ops.is_empty();
        let mut skipped=0;
        let id=&input["id"];
        match input["step"].as_str(){
            Some("connect")=>{},
            Some("sales"|"invoices")=>{
                let sale=input["step"]=="sales";
                let kind=if sale{"deal"}else{"invoice"};
                let entries=input["rows"].as_array().filter(|a|a.len()<=100).ok_or_else(||invalid("Choose up to 100 rows."))?;
                let mut seen=BTreeSet::new();
                let mut added=0;
                let watched=sale && input["watched"]==true;
                let mut contacts=BTreeMap::<String,String>::new();
                for row in entries{
                    let who=text(&row["client"])?;
                    let title=text(&row["title"])?;
                    let price=cents(&row["usd"])?;
                    let stage=row["stage"].as_u64().filter(|i|*i<=if sale{3}else{2}).ok_or_else(||invalid("Unknown row status."))?;
                    let key=(who.to_lowercase(),title.to_lowercase());
                    if !seen.insert(key.clone()){return Err(invalid("Repeated client and reference. Give each item a distinct title."))}
                    if watched && values(&rows,"deal").any(|r|
                        text(&r["fields"]["title"]).is_ok_and(|v|v.to_lowercase()==key.1) &&
                        !client(&rows,r).is_ok_and(|v|v.to_lowercase()==key.0)){
                        return Err(invalid(format!("{title} already belongs to a different customer.")))
                    }
                    if !sale && input["watched"]==true && values(&rows,kind).any(|r|
                        text(&r["fields"]["title"]).is_ok_and(|v|v.to_lowercase()==key.1) &&
                        !client(&rows,r).is_ok_and(|v|v.to_lowercase()==key.0)){
                        return Err(invalid(format!("Check the customer for {title}.")))
                    }
                    let mut existing=values(&rows,kind).filter(|r|client(&rows,r).is_ok_and(|v|v.to_lowercase()==key.0) &&
                        text(&r["fields"]["title"]).is_ok_and(|v|v.to_lowercase()==key.1));
                    if let Some(r)=existing.next(){
                        if existing.next().is_some() || r["fields"]["cents"].as_f64()!=Some(price as f64){
                            return Err(invalid(format!("Check the amount or duplicate references for {title}.")))
                        }
                        if !sale && stage==2 && r["fields"]["open"]==true && input["reconcile"]==true {
                            let count=payment(&rows,r,&mut ops)?;
                            summary.push(format!("Mark paid · {who} · {title} · ${:.2} · {count} reminders closed",price as f64/100.));
                            continue
                        }
                        skipped+=1;
                        summary.push(format!("Keep existing · {who} · {title}"));
                        continue
                    }
                    added+=1;
                    let rid=new_id(&tx,kind)?;
                    if sale{
                        let mut matching=values(&rows,"contact").filter(|r|
                            text(&r["fields"]["name"]).is_ok_and(|v|v.to_lowercase()==key.0));
                        let found=if watched{matching.next()}else{None};
                        let contact=if let Some(c)=found{
                            if matching.next().is_some(){return Err(invalid(format!("Multiple contacts named {who}. Resolve duplicates before importing.")))}
                            summary.push(format!("Use existing contact · {who}"));
                            c["id"].as_str().unwrap().to_owned()
                        }else if let Some(id)=contacts.get(&key.0){
                            id.clone()
                        }else{
                            let id=new_id(&tx,"contact")?;
                            ops.push(put("contact",&id,0,json!({"name":who})));
                            if watched{contacts.insert(key.0.clone(),id.clone());}
                            id
                        };
                        ops.push(put("deal",&rid,0,json!({"contact":contact,"title":title,"cents":price,"open":stage<2,
                            "stage":if stage==2{"won"}else if stage==1{"negotiating"}else{"proposal"}})));
                        if stage<2{ops.push(put("task",&new_id(&tx,"task")?,0,json!({"deal":rid,"contact":contact,"title":if watched{format!("Follow up on {title}")}else{title.into()},"done":false})));}
                    }else{
                        ops.push(put("invoice",&rid,0,json!({"client":who,"title":title,"cents":price,"open":stage!=2})));
                        if stage==1{ops.push(put("reminder",&new_id(&tx,"reminder")?,0,json!({"invoice":rid,"active":true,"title":format!("Check payment for {title}")})));}
                    }
                    let state=if sale{["New","Contacted","Won","Lost"][stage as usize]}else{["Unpaid","Reminder","Paid"][stage as usize]};
                    let task=if watched && stage<2{" + follow-up"}else{""};
                    summary.push(format!("{who} · {title} · ${:.2} · {state}{task}",price as f64/100.));
                }
                if values(&rows,kind).count()+added>100 || sale && values(&rows,"contact").count()+if watched{contacts.len()}else{added}>100{
                    return Err(invalid("This import exceeds the 100-row live view limit."))
                }
            }
            Some("assign_owner")=>{
                let owner=text(&input["owner"])?;
                let deal=lookup(&rows,"deal",id)?;
                let link=&lookup(&rows,"handoff",id)?["fields"];
                let project=lookup(&rows,"project",&link["project"])?;
                let who=client(&rows,deal)?;
                if deal["fields"]["stage"]!="won" || link["deal"]!=*id || !link["invoice"].is_null()
                    || project["fields"]["open"]!=true || project["fields"]["client"]!=who
                    || values(&rows,"handoff").any(|h|h["id"]!=*id &&
                        (h["fields"]["project"]==project["id"] || h["fields"]["deal"]==*id)){
                    return Err(invalid("Check the deal and project links before assigning an owner."))
                }
                let mut active=values(&rows,"assignment").filter(|a|
                    a["fields"]["project"]==project["id"] && a["fields"]["active"]==true);
                if let Some(a)=active.next(){
                    if active.next().is_some() || a["fields"]["owner"].as_str().is_none_or(|v|!v.trim().is_empty()){
                        return Err(invalid("Review the existing assignments before changing the owner."))
                    }
                    ops.push(patch(a,json!({"owner":owner})));
                }else{
                    ops.push(put("assignment",&new_id(&tx,"assignment")?,0,
                        json!({"project":project["id"],"active":true,"owner":owner})));
                }
                summary.push(format!("Client · {who}"));
                summary.push(format!("Existing project · {}",text(&project["fields"]["title"])?));
                summary.push(format!("Unassigned → {owner}"));
                summary.push("Project hours and billing stay unchanged.".into());
            }
            Some("win")=>{
                let deal=lookup(&rows,"deal",id)?;
                let f=&deal["fields"];
                let who=client(&rows,deal)?;
                let owner=text(&input["owner"])?;
                let hours=input["hours"].as_u64().filter(|h|(1..=999999999).contains(h)).ok_or_else(||invalid("Enter positive whole project hours."))?;
                if (f["open"]!=true && f["stage"]!="won") || values(&rows,"handoff").any(|h|h["fields"]["deal"]==*id){
                    return Err(invalid("This deal is already linked or closed."))
                }
                let project=new_id(&tx,"project")?;
                if f["stage"]!="won" || f["open"]!=false {
                    ops.push(patch(deal,json!({"open":false,"stage":"won"})));
                }
                ops.push(put("project",&project,0,json!({"title":f["title"],"client":who,"open":true,"hours":hours})));
                ops.push(put("assignment",&new_id(&tx,"assignment")?,0,json!({"project":project,"active":true,"owner":owner})));
                ops.push(put("handoff",id.as_str().unwrap(),0,json!({"deal":id,"project":project,"receipt":"","invoice":null})));
                summary.push(format!("{} · {who} · {}",if f["stage"]=="won"{"Won deal"}else{"Win"},text(&f["title"])?));
                summary.push(format!("Create project · {owner} · {hours} hours"));
                summary.push("Wait for delivery evidence before creating an invoice.".to_string());
            }
            Some(step @ ("match_invoice"|"follow_up"|"create_invoice"))=>{
                // Only offer the same resolution that Review would show at this cursor.
                let board=self.board_from_snapshot(&tx,&rows)?;
                let check=board["checks"].as_array().unwrap().iter()
                    .find(|c|c["id"]==*id && c["billing_step"]==step)
                    .ok_or_else(||invalid("This billing action is unavailable. Refresh Review and check the linked records."))?;
                let who=text(&check["client"])?;
                let price=check["cents"].as_i64().ok_or_else(||invalid("Check the agreed amount."))?;
                let display=cross_checks::usd(price);
                summary.push(format!("Client · {who}"));
                if step=="create_invoice" {
                    let number=text(&input["number"])?;
                    let receipt=text(&input["receipt"])?;
                    let link=lookup(&rows,"handoff",id)?;
                    if check["receipt"].as_str().is_some_and(|s|!s.trim().is_empty() && s.trim()!=receipt){
                        return Err(invalid("Keep the existing delivery reference."))
                    }
                    if values(&rows,"invoice").count()>=100 || values(&rows,"invoice").any(|i|
                        text(&i["fields"]["title"]).is_ok_and(|v|v.eq_ignore_ascii_case(number))){
                        return Err(invalid("Check the invoice number or the 100-invoice limit."))
                    }
                    let invoice=new_id(&tx,"invoice")?;
                    ops.push(put("invoice",&invoice,0,json!({"title":number,"client":who,"open":true,"cents":price})));
                    ops.push(patch(link,json!({"invoice":invoice,"receipt":receipt})));
                    summary.push(format!("Closed work · {}",text(&check["title"])?));
                    summary.push(format!("Delivery evidence · {receipt}"));
                    summary.push(format!("Create unpaid invoice · {number} · {display}"));
                    summary.push("Confirm this work has not already been billed elsewhere.".into());
                }else{
                    let bill=lookup(&rows,"invoice",&check["invoice"])?;
                    let number=text(&check["invoice_title"])?;
                    summary.push(format!("Invoice · {number}"));
                    if step=="match_invoice" {
                        let old=check["invoice_cents"].as_i64().ok_or_else(||invalid("Check the invoice amount."))?;
                        ops.push(patch(bill,json!({"cents":price})));
                        summary.push(format!("Current amount · {}",cross_checks::usd(old)));
                        summary.push(format!("New amount · {display} · matches the won deal"));
                        summary.push("Confirm the agreed price. Check discounts and partial billing first.".into());
                    }else{
                        ops.push(put("reminder",&new_id(&tx,"reminder")?,0,
                            json!({"invoice":bill["id"],"active":true,"title":format!("Check payment for {number}")})));
                        summary.push(format!("Keep {display} unpaid. Save a local reminder to check payment."));
                        summary.push("Check the due date and receipts before contacting the client.".into());
                    }
                }
            }
            Some("deliver")=>{
                let deal=lookup(&rows,"deal",id)?;
                let h=lookup(&rows,"handoff",id)?;
                let project=lookup(&rows,"project",&h["fields"]["project"])?;
                let receipt=text(&input["receipt"])?;
                let number=text(&input["number"])?;
                let who=client(&rows,deal)?;
                let price=deal["fields"]["cents"].as_f64().filter(|p|*p>0. && p.fract()==0.).ok_or_else(||invalid("Check the deal amount."))?;
                if h["fields"]["deal"]!=*id || !h["fields"]["invoice"].is_null() || project["fields"]["open"]!=true ||
                    deal["fields"]["stage"]!="won" || !values(&rows,"assignment").any(|a|a["fields"]["project"]==project["id"] && a["fields"]["active"]==true){
                    return Err(invalid("Delivery requires a won deal and an open, assigned project."))
                }
                if values(&rows,"invoice").count()>=100 || values(&rows,"invoice").any(|i|text(&i["fields"]["title"]).is_ok_and(|v|v.eq_ignore_ascii_case(number))){
                    return Err(invalid("Check the invoice number or the 100-invoice limit."))
                }
                let invoice=new_id(&tx,"invoice")?;
                ops.push(patch(project,json!({"open":false})));
                ops.push(put("invoice",&invoice,0,json!({"title":number,"client":who,"open":true,"cents":price as i64})));
                ops.push(patch(h,json!({"invoice":invoice,"receipt":receipt})));
                summary.push(format!("Complete · {who} · {}",text(&project["fields"]["title"])?));
                summary.push(format!("Delivery evidence · {receipt}"));
                summary.push(format!("Create unpaid invoice · {number} · ${:.2}",price/100.));
            }
            Some("pay")=>{
                let invoice=lookup(&rows,"invoice",id)?;
                let count=payment(&rows,invoice,&mut ops)?;
                summary.push(format!("Record full payment · {} · {}",client(&rows,invoice)?,text(&invoice["fields"]["title"])?));
                summary.push(format!("USD {:.2} · Close {count} active reminders.",invoice["fields"]["cents"].as_f64().ok_or_else(||invalid("Invalid invoice balance."))?/100.));
            }
            _=>return Err(invalid("Unknown workflow action."))
        }
        let request=json!({"at":input["at"],"request_id":new_id(&tx,"flow")?,"ops":ops,"company":workspace::identity(&tx)?,
            "reason":"Reviewed sales, delivery and invoicing workflow."});
        if !ops.is_empty(){
            if ops.len()>512{return Err(invalid("Too many changes in one review."))}
            let cursor=sequence(&tx)?+1;
            let effects=apply(&tx,&ops,cursor)?;
            watch::refresh(&tx,&effects,cursor)?;
            snapshot(&tx)?;
        }
        tx.rollback().map_err(sql)?;
        Ok(json!({"request":request,"summary":summary,"setup":setup,"skipped":skipped}))
    }
}

#[test]
fn watched_sales_reuse_clients_and_guard_against_replay(){
    let mut db=Store::memory(None).unwrap();
    let mut input=json!({"step":"sales","watched":true,"company":"Test","at":0,"rows":[
        {"client":"River","title":"Order 01","stage":0,"usd":125},
        {"client":"River","title":"Order 02","stage":2,"usd":250}]});
    let plan=db.live_plan(&input).unwrap();
    assert_eq!(db.record_cursor().unwrap(),0);
    db.record_write(&plan["request"],false).unwrap();
    let rows=snapshot(&db.db).unwrap();
    assert_eq!(values(&rows,"contact").count(),1);
    assert_eq!(values(&rows,"task").count(),1);
    assert_eq!(values(&rows,"deal").count(),2);
    assert!(db.live_plan(&input).is_err());
    input["at"]=json!(1);
    assert_eq!(db.live_plan(&input).unwrap()["request"]["ops"],json!([]));
    input["rows"][0]["client"]=json!("Elsewhere");
    assert!(db.live_plan(&input).is_err());
    input["rows"][0]["client"]=json!("River");
    input["rows"][0]["title"]=json!("Order 03");
    let next=db.live_plan(&input).unwrap();
    db.record_write(&next["request"],false).unwrap();
    assert_eq!(values(&snapshot(&db.db).unwrap(),"contact").count(),1);
}

// Trusted desktop only. The viewer supplies rows, never executable operations.
impl Store {
    pub fn sales_rule_owner(&self)->Result<(String,String),Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        let actor=self.record_actor(true)?;
        let snapshot=snapshot(&tx)?; let company=profile(&snapshot)?.ok_or_else(||invalid("Set up Company first."))?;
        Ok((actor,company.to_owned()))
    }

    pub fn save_watched_orders(&mut self,owner:&(String,String),token:&str,orders:&[J])->Result<usize,Reject>{
        if orders.is_empty() || orders.len()>10{return Err(invalid("Review batches over 10 orders manually."))}
        let at=self.record_cursor()?;
        if &self.sales_rule_owner()?!=owner{return Err(invalid("The owner or company changed."))}
        let mut plan=self.live_plan(&json!({"at":at,"step":"sales","watched":true,"rows":orders}))?;
        if plan["setup"]==true{return Err(invalid("Finish setting up Company first."))}
        let request=&mut plan["request"];
        let ops=request["ops"].as_array().ok_or_else(||invalid("Missing sales plan."))?;
        if ops.iter().any(|op|op["op"]!="put" || op["version"]!=0 ||
            !matches!(op["type"].as_str(),Some("deal"|"contact"|"task"))){
            return Err(invalid("This change requires manual review."))
        }
        let count=ops.iter().filter(|op|op["type"]=="deal").count();
        if count>0{
            request["reason"]=json!("Owner-approved watched file rule · new sales orders");
            self.write_as(request,false,Some((&owner.0,token,count)),None)?;
        }
        Ok(count)
    }
}

#[test]
fn watched_rule_is_owner_bound_and_create_only(){
    let mut db=Store::memory(None).unwrap();
    assert!(db.sales_rule_owner().is_err());
    let plan=db.live_plan(&json!({"at":0,"step":"connect","company":"Studio"})).unwrap();
    db.record_write(&plan["request"],false).unwrap();
    let owner=db.sales_rule_owner().unwrap();
    let token=db.approve_local_rule(&owner.0,"sales",std::path::Path::new("orders.csv"),"Save new orders").unwrap();
    let rows=[json!({"client":"A","title":"Order 01","usd":1800,"stage":0})];
    assert!(db.save_watched_orders(&owner,&token,&vec![rows[0].clone();11]).is_err());
    assert_eq!(db.save_watched_orders(&owner,&token,&rows).unwrap(),1);
    assert_eq!(db.save_watched_orders(&owner,&token,&rows).unwrap(),0);
    let mut conflict=rows.clone();
    conflict[0]["usd"]=json!(2500);
    assert!(db.save_watched_orders(&owner,&token,&conflict).is_err());
    db.add_member("Owner",None).unwrap();
    assert!(db.save_watched_orders(&owner,&token,&rows).is_err());
    let guest=db.add_member("Other",Some("viewer")).unwrap();
    db.act_as(Some(&guest.id));
    assert!(db.sales_rule_owner().is_err());
}

#[test]
fn invoice_alert_preview_needs_confirmation_and_exact_match(){
    let mut db=Store::memory(None).unwrap();
    let mut q=json!({"at":0,"company":"Demo","step":"invoices","reconcile":true,"watched":true,
        "rows":[{"title":"I-1","client":"Cedar","usd":100,"stage":1}]});
    let plan=db.live_plan(&q).unwrap();
    db.record_write(&plan["request"],false).unwrap();
    q["at"]=json!(1);q["rows"][0]["stage"]=json!(2);
    q["rows"][0]["client"]=json!("Different");
    assert!(db.live_plan(&q).is_err());
    q["rows"][0]["client"]=json!("Cedar");
    q["rows"][0]["usd"]=json!(99);
    assert!(db.live_plan(&q).is_err());
    q["rows"][0]["usd"]=json!(100);
    let plan=db.live_plan(&q).unwrap();
    assert_eq!(db.record_cursor().unwrap(),1);
    assert_eq!(plan["request"]["ops"].as_array().unwrap().len(),2);
    db.record_write(&plan["request"],false).unwrap();
    let rows=snapshot(&db.db).unwrap();
    assert_eq!(values(&rows,"invoice").next().unwrap()["fields"]["open"],false);
    assert_eq!(values(&rows,"reminder").next().unwrap()["fields"]["active"],false);
}

#[path="resolution.rs"] mod resolution;
