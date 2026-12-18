// Only native, owner-confirmed changes. Source text supplies values, never operations.
use super::*;

impl Store{
    pub fn resolution_plan(&self,input:&J)->Result<J,Reject>{
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        let actor=self.record_actor(true)?;
        check_base(&tx,input)?;
        let rows=snapshot(&tx)?;
        let mut ops=vec![];
        let mut summary=vec![];
        let company=if let Some(name)=profile(&rows)?{name}else{
            let name=text(&input["company"])?;
            if fields(&tx,"organization").is_err(){
                ops.push(json!({"op":"define","type":"organization","fields":{"name":"text","currency":"text"}}));
            }
            ops.push(put("organization","profile",0,json!({"name":name,"currency":"USD"})));
            summary.push(format!("Create company · {name} (USD)"));
            name
        };
        let title=text(&input["title"])?;
        let target=match input["action"].as_str(){
            Some("review")=>{
                let p=Process{key:"flow_kit_reviews".into(),subject:"review item".into(),requirement:"a verification note".into()};
                if fields(&tx,&p.key).is_err(){
                    ops.extend(p.definitions());
                    summary.push("Set up review items in Company.".into());
                }else{
                    let [item,proof,view,rule]=p.definitions();
                    let stored:String=tx.query_row("SELECT rule FROM record_watches WHERE name=?",[&p.key],|r|r.get(0)).map_err(sql)?;
                    if fields(&tx,&p.key)?!=item["fields"] || fields(&tx,"flow_kit_reviews_proof")?!=proof["fields"]
                        || views::load(&tx,&p.key)?!=view["query"] || decode(stored)?!=rule{
                        return Err(invalid("Check the existing review workflow."))
                    }
                }
                let existing:Option<String>=tx.query_row("SELECT id FROM records WHERE kind=? AND json_extract(body,'$.title')=?",
                    params![p.key,title],|r|r.get(0)).optional().map_err(sql)?;
                if existing.is_some(){return Err(invalid("This review already exists in Company. Check its verification note."))}
                summary.push(format!("Add review item · {title}"));
                put(&p.key,&new_id(&tx,"review")?,0,json!({"title":title}))
            }
            Some("remind"|"assign")=>{
                let invoice=input["action"]=="remind";
                let area=if invoice{Area::Invoices}else{Area::Projects};
                let (kind,child)=if invoice{("invoice","reminder")}else{("project","assignment")};
                let who=text(&input["client"])?;
                if fields(&tx,kind).is_err(){
                    ops.extend(area.definitions());
                    summary.push(format!("Set up the {kind} workflow."));
                }else{
                    for def in area.definitions(){
                        if def["op"]=="define" && fields(&tx,text(&def["type"])? )?!=def["fields"]{
                            return Err(invalid("Existing company fields differ. Check the workflow first."))
                        }
                    }
                }
                let mut found=values(&rows,kind).filter(|r|text(&r["fields"]["title"]).is_ok_and(|v|v.to_lowercase()==title.to_lowercase()) &&
                    (invoice || text(&r["fields"]["client"]).is_ok_and(|v|v.to_lowercase()==who.to_lowercase())));
                let id=if let Some(r)=found.next(){
                    let f=&r["fields"];
                    if found.next().is_some() || f["open"]!=true || text(&f["client"])?.to_lowercase()!=who.to_lowercase()
                        || invoice && f["cents"].as_f64()!=input["cents"].as_f64(){
                        return Err(invalid("Conflicting or closed record. Check Company before continuing."))
                    }
                    if values(&rows,child).any(|c|c["fields"][kind]==r["id"] && c["fields"]["active"]==true){
                        return Err(invalid(if invoice{"An active reminder already exists."}else{"An owner is already assigned."}))
                    }
                    summary.push(format!("Use existing {kind} · {title}"));
                    text(&r["id"])?.to_owned()
                }else{
                    let id=new_id(&tx,kind)?;
                    let mut body=json!({"title":title,"client":who,"open":true});
                    if invoice{
                        body["cents"]=input["cents"].clone();
                        summary.push(format!("Add unpaid invoice · {title}"));
                    }else{
                        let hours=input["hours"].as_u64().filter(|v|(1..=999999999).contains(v)).ok_or_else(||invalid("Enter estimated whole hours for this new project."))?;
                        body["hours"]=json!(hours);
                        summary.push(format!("Add project · {title} · {hours} hours"));
                    }
                    ops.push(put(kind,&id,0,body));
                    id
                };
                let body=if invoice{
                    let price=input["cents"].as_u64().filter(|v|(1..=99_999_999_999).contains(v)).ok_or_else(||invalid("Check the invoice amount."))?;
                    summary.push(format!("Save a reminder to check payment · USD {:.2}",price as f64/100.));
                    json!({"invoice":id,"title":format!("Check payment for {title}"),"active":true})
                }else{
                    let owner=text(&input["owner"])?;
                    summary.push(format!("Assign to {owner}"));
                    json!({"project":id,"owner":owner,"active":true})
                };
                put(child,&new_id(&tx,child)?,0,body)
            }
            _=>return Err(invalid("Unknown action."))
        };
        ops.push(target.clone());
        let request=json!({"at":input["at"],"company":workspace::identity(&tx)?,"request_id":new_id(&tx,"resolve")?,
            "ops":ops,"reason":"Owner reviewed a finding from watched files."});
        let cursor=sequence(&tx)?+1;
        let effects=apply(&tx,&ops,cursor)?;
        watch::refresh(&tx,&effects,cursor)?;
        snapshot(&tx)?;
        let mut result=json!({"request":request,"summary":summary,"actor":actor,"company":company,"target":target});
        let topic=match input["action"].as_str(){
            Some("remind")=>"Payment reminder",
            Some("assign")=>"Project assignment",
            _=>match input["topic"].as_str(){
                Some("Invoice mismatch")=>"Invoice mismatch",
                Some("Billing check")=>"Billing check",
                Some("Deadline review")=>"Deadline review",
                _=>"Review item"
            }
        };
        result["memory"]=json!({"topic":topic,"client":input["client"].as_str().unwrap_or("Company"),"reference":title});
        trials::attach(&tx,&mut result)?;
        tx.rollback().map_err(sql)?;
        Ok(result)
    }

    pub fn confirm_resolution(&mut self,plan:&J)->Result<(),Reject>{
        self.write_as(&plan["request"],false,None,Some(plan))?;
        let t=&plan["target"];
        let stored:Option<String>=self.db.query_row("SELECT body FROM records WHERE kind=? AND id=?",
            params![text(&t["type"])?,text(&t["id"])?],|r|r.get(0)).optional().map_err(sql)?;
        if stored.map(decode).transpose()?.as_ref()!=Some(&t["fields"]){
            return Err(invalid("Saved, but the result changed. Check Company before retrying."))
        }
        Ok(())
    }
}

#[test]
fn owner_actions_preview_verify_and_reject_duplicates(){
    let mut db=Store::memory(None).unwrap();
    for (i,mut input) in [
        json!({"action":"remind","client":"Cedar","title":"INV-102","cents":625000}),
        json!({"action":"assign","client":"Fieldwork","title":"Onboarding","owner":"Ana","hours":16}),
        json!({"action":"review","title":"Check billing for order 0004"})
    ].into_iter().enumerate(){
        input["company"]=json!("Demo");
        input["at"]=json!(i);
        let plan=db.resolution_plan(&input).unwrap();
        assert_eq!(db.record_cursor().unwrap(),i as i64);
        db.confirm_resolution(&plan).unwrap();
        assert_eq!(db.record_cursor().unwrap(),i as i64+1);
        input["at"]=json!(i+1);
        assert!(db.resolution_plan(&input).is_err());
    }
    let report=db.record_watch().unwrap();
    assert!(db.processes(&report).unwrap().iter().any(|p|p.key=="flow_kit_reviews"));
    let q=json!({"action":"remind","at":3,"title":"INV-103","client":"A","cents":100});
    let plan=db.resolution_plan(&q).unwrap();
    db.add_member("Owner",None).unwrap();
    assert!(db.confirm_resolution(&plan).is_err());
    assert_eq!(db.record_cursor().unwrap(),3);
}
