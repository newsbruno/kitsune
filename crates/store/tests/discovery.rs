use medium_store::{Store,records::Area};
use serde_json::json;

#[test]
fn three_workflows_share_one_company_and_independent_evidence() {
    let mut db=Store::memory(None).unwrap();
    db.save_work(0,Area::Projects,["Lumen","Alex","Launch","42"]).unwrap();
    assert!(db.record_schema().unwrap()["types"].get("deal").is_none());
    db.save_work(1,Area::Invoices,["","Alex","INV-24","1700"]).unwrap();
    db.save_deal(2,"","Rae","Packaging","800").unwrap();
    let page=db.record_watch().unwrap();
    let id=page["watches"]["staffing"]["rows"][0]["id"].as_str().unwrap();
    assert!(db.work_draft(Area::Projects,id,3,"").is_err());
    let req=db.work_draft(Area::Projects,id,3,"Jordan").unwrap();
    let preview=db.record_simulate(&req).unwrap();
    assert_eq!(preview["after"]["staffing"]["rows"][0]["status"],"covered");
    assert_eq!(preview["after"]["collections"]["rows"][0]["status"],"missing");
    assert_eq!(db.record_watch().unwrap(),page);
    db.record_write(&req,true).unwrap();
    db.record_decide(1,true).unwrap();
    assert!(db.work_draft(Area::Projects,id,4,"Lee").is_err());
    let invoice=&page["watches"]["collections"]["rows"][0];
    let req=db.work_draft(Area::Invoices,invoice["id"].as_str().unwrap(),4,"").unwrap();
    db.record_write(&req,true).unwrap();
    db.record_decide(2,true).unwrap();
    let latest=db.record_watch().unwrap();
    assert_eq!(latest["watches"]["collections"]["rows"][0]["status"],"covered");
    assert_eq!(latest["watches"]["follow_up"]["rows"][0]["status"],"missing");
    assert_eq!(db.record_query(&json!({"type":"organization"})).unwrap()["rows"][0]["fields"]["name"],"Lumen");
    assert!(db.save_work(4,Area::Invoices,["","Other","INV-25","1"]).is_err());
    assert!(db.company_snapshot().unwrap().files["watches/staffing.json"].contains("Launch"));
}

#[test]
fn new_rules_are_scoped_by_identity_and_evidence_needs_approval() {
    let mut db=Store::memory(None).unwrap();
    assert!(db.create_process(0,["Lumen","shipment","receipt",""]).is_err());
    let a=db.create_process(0,["Lumen","shipment","a receipt","Box 31"]).unwrap();
    let b=db.create_process(1,["Lumen","visita","assinatura","Box 31"]).unwrap();
    assert!(db.create_process(2,["Lumen","Shipment","a receipt","Box 32"]).is_err());
    db.add_process_item(2,&a.key,"Box 31").unwrap();
    let report=db.record_watch().unwrap();
    assert_eq!(db.processes(&report).unwrap().len(),2);
    let id=report["watches"][&a.key]["rows"][0]["id"].as_str().unwrap();
    assert!(db.proof_draft(3,&b.key,id,"X").is_err());
    assert!(db.proof_draft(3,&a.key,id," ").is_err());
    let req=db.proof_draft(3,&a.key,id,"R17").unwrap();
    let sim=db.record_simulate(&req).unwrap();
    assert_eq!(sim["after"][&a.key]["rows"][0]["status"],"covered");
    assert_eq!(sim["after"][&a.key]["rows"][1]["status"],"missing");
    assert_eq!(sim["after"][&b.key]["rows"][0]["status"],"missing");
    db.record_write(&req,true).unwrap();
    assert_eq!(report,db.record_watch().unwrap());
    db.record_decide(1,true).unwrap();
    assert!(db.proof_draft(4,&a.key,id,"R18").is_err());
    assert!(db.add_process_item(3,&a.key,"Box 32").is_err());
    db.save_deal(4,"","Rae","Make boxes","200").unwrap();
    assert!(db.company_snapshot().unwrap().files[&format!("watches/{}.json",a.key)].contains("Box 31"));
}
