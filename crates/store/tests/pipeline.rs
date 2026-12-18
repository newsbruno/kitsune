use medium_store::{Store,records::Area};
use serde_json::{json,Value as J};

fn apply(db:&mut Store,v:J)->J {
    let plan=db.live_plan(&v).unwrap();
    db.record_write(&plan["request"],false).unwrap()
}

#[test]
fn win_deliver_pay_reopen_and_replay(){
    let dir=std::env::temp_dir().join(format!("kit-flow-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&dir).unwrap();
    let path=dir.join("flow.db");
    let mut db=Store::open(&path,None).unwrap();
    let mut sales=json!({"at":0,"step":"sales","company":"Studio","rows":[
        {"client":"Alex","title":"Website","usd":2450.55,"stage":0},
        {"client":"Alex","title":"Brand","usd":375,"stage":1}]});
    let plan=db.live_plan(&sales).unwrap();
    assert_eq!(db.live_board().unwrap()["at"],0);
    let receipt=db.record_write(&plan["request"],false).unwrap();
    assert_eq!(db.record_write(&plan["request"],false).unwrap(),receipt);
    sales["at"]=json!(1);
    let again=db.live_plan(&sales).unwrap();
    assert_eq!(again["skipped"],2);
    assert_eq!(again["request"]["ops"],json!([]));
    sales["rows"][0]["usd"]=json!(5);
    assert!(db.live_plan(&sales).is_err());
    let board=db.live_board().unwrap();
    let deal=board["sales"].as_array().unwrap().iter().find(|r|r["title"]=="Website").unwrap();
    let id=&deal["id"];
    let win=json!({"at":1,"step":"win","id":id,"owner":"Rae","hours":24});
    let pending=db.live_plan(&win).unwrap();
    db.record_write(&pending["request"],true).unwrap();
    assert_eq!(db.live_board().unwrap()["at"],1);
    db.record_decide(1,true).unwrap();
    let watch=db.record_watch().unwrap();
    assert_eq!(watch["watches"]["staffing"]["rows"][0]["status"],"covered");
    assert_eq!(watch["watches"]["follow_up"]["rows"].as_array().unwrap().len(),1);
    let mut deliver=json!({"at":2,"step":"deliver","id":id,"receipt":"","number":"INV-042"});
    assert!(db.live_plan(&deliver).is_err());
    deliver["receipt"]=json!("Signed receipt 123");
    apply(&mut db,deliver.clone());
    deliver["at"]=json!(3);
    assert!(db.live_plan(&deliver).is_err());
    let invoice=db.live_board().unwrap()["invoices"][0].clone();
    assert_eq!(invoice["cents"],245055);
    let iid=invoice["id"].as_str().unwrap();
    let mut pay=json!({"at":3,"step":"pay","id":iid});
    let old=db.live_plan(&pay).unwrap();
    let remind=db.work_draft(Area::Invoices,iid,3,"").unwrap();
    db.record_write(&remind,false).unwrap();
    assert_eq!(db.record_write(&old["request"],false).unwrap_err().code,"stale_evidence");
    pay["at"]=json!(4);
    apply(&mut db,pay);
    drop(db);
    let db=Store::open(&path,None).unwrap();
    assert_eq!(db.live_board().unwrap()["invoices"][0]["detail"],"Paid");
    assert_eq!(db.record_query(&json!({"view":"kit_delivery"})).unwrap()["rows"][0]["fields"]["receipt"],"Signed receipt 123");
    assert_eq!(db.record_query(&json!({"type":"reminder"})).unwrap()["rows"][0]["fields"]["active"],false);
    drop(db);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn existing_company_preserved_and_bad_batch_is_atomic(){
    let mut db=Store::memory(None).unwrap();
    db.save_work(0,Area::Invoices,["Studio","Alex","First","300"]).unwrap();
    let mut req=json!({"at":1,"step":"invoices","rows":[{"client":"Alex","title":"A","stage":1,"usd":34.32},{"client":"Sam","title":"B","stage":2,"usd":0.001}]});
    assert!(db.live_plan(&req).is_err());
    assert_eq!(db.live_board().unwrap()["invoices"].as_array().unwrap().len(),1);
    req["rows"][1]["usd"]=json!(12);
    apply(&mut db,req);
    assert_eq!(db.live_board().unwrap()["company"],"Studio");
    assert_eq!(db.record_query(&json!({"view":"kit_invoices"})).unwrap()["rows"].as_array().unwrap().len(),3);
}

#[test]
fn company_bound_app_survives_five_edits_and_rejects_detach(){
    let mut db=Store::memory(None).unwrap();
    apply(&mut db,json!({"at":0,"step":"connect","company":"Studio"}));
    let mut rev=db.commit(&json!({"base":0,"author":"claude","ops":[
        {"op":"space","space":"custom_bill"},
        {"op":"create","space":"custom_bill","id":"billing","node":{"kind":"state","source":"records.kit_invoices","value":["list"]}},
        {"op":"create","space":"custom_bill","id":"counter","node":{"kind":"text","text":["len",["@","billing","value"]]}}
    ]})).unwrap().revision;
    db.save_work(1,Area::Invoices,["","Atlas","007","155"]).unwrap();
    for i in 0..5{
        rev=db.commit(&json!({"base":rev,"author":"codex","ops":[{"op":"patch","space":"custom_bill","id":"counter","fields":{"size":18+i}}]})).unwrap().revision;
        let w=db.read_live().unwrap().1;
        assert_eq!(w.spaces["custom_bill"]["billing"]["value"][1][2],"007");
    }
    let bad=json!({"base":rev,"author":"codex","ops":[{"op":"patch","space":"custom_bill","id":"billing","fields":{"source":"local"}}]});
    assert_eq!(db.commit(&bad).err().unwrap().code,"live_binding");
    assert_eq!(db.read().unwrap().1.spaces["custom_bill"]["billing"]["value"],json!(["list"]));
}

#[test]
fn import_paid_is_opt_in_and_builder_needs_owner(){
    let mut db=Store::memory(None).unwrap();
    let mut v=json!({"step":"invoices","company":"North","at":0,"rows":[{"client":"Studio","title":"INV-01","usd":135,"stage":1}]});
    apply(&mut db,v.clone());
    v["at"]=json!(1);
    v["rows"][0]["stage"]=json!(2);
    assert_eq!(db.live_plan(&v).unwrap()["request"]["ops"],json!([]));
    v["reconcile"]=json!(true);
    let owner=db.add_member("Ana",None).unwrap();
    let builder=db.add_member("Bea",Some("builder")).unwrap();
    let viewer=db.add_member("Ben",Some("viewer")).unwrap();
    db.act_as(Some(&viewer.id));
    assert!(db.live_plan(&v).is_err());
    db.act_as(Some(&builder.id));
    let req=db.live_plan(&v).unwrap()["request"].clone();
    assert!(db.record_write(&req,false).is_err());
    db.record_write(&req,true).unwrap();
    assert!(db.record_decide(1,true).is_err());
    assert_eq!(db.live_board().unwrap()["at"],1);
    db.act_as(Some(&owner.id));
    db.record_decide(1,true).unwrap();
    assert_eq!(db.live_board().unwrap()["invoices"][0]["detail"],"Paid");
    assert_eq!(db.record_query(&json!({"type":"reminder"})).unwrap()["rows"][0]["fields"]["active"],false);
}
