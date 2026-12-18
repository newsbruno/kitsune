use medium_store::Store;
use serde_json::{Value as J,json};

fn sample()->Store {
    let mut s=Store::memory(None).unwrap();
    s.initialize_studio().unwrap();
    s
}

#[test]
fn watch_is_durable_and_ambiguous_links_need_a_person(){
    let path=std::env::temp_dir().join(format!("studio-{}-{}.db",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    {
        let mut s=Store::open(&path,None).unwrap();
        s.initialize_studio().unwrap();
        let before=s.record_watch().unwrap();
        let rows=&before["watches"]["follow_up"]["rows"];
        assert_eq!(rows[0]["status"],"missing");
        assert_eq!(rows[1]["status"],"ambiguous");
        assert_eq!(rows[2]["status"],"covered");
        assert_eq!(rows.as_array().unwrap().len(),3);
        assert!(s.follow_up_draft("D2",1).is_err());
        let req=s.studio_draft("D2",1).unwrap();
        let preview=s.record_simulate(&req).unwrap();
        assert_eq!(preview["after"]["follow_up"]["rows"][1]["status"],"covered");
        assert_eq!(s.record_watch().unwrap(),before);
        assert_eq!(s.record_reviews().unwrap()["pending"],json!([]));
        s.record_write(&req,true).unwrap();
        assert_eq!(s.record_watch().unwrap(),before);
        s.record_decide(1,true).unwrap();
    }
    {
        let mut s=Store::open(&path,None).unwrap();
        s.initialize_studio().unwrap();
        assert_eq!(s.record_watch().unwrap()["watches"]["follow_up"]["rows"][1]["status"],"covered");
        let snapshot=s.company_snapshot().unwrap();
        assert_eq!(snapshot.at,2);
        assert!(snapshot.files["history.json"].contains("discovery call"));
        assert!(snapshot.files["links/deal/D2.json"].contains("task/T2.json"));
        assert!(snapshot.files["links/task/T2.json"].contains("deal/D2.json"));
        assert!(snapshot.browse("../../outside").is_err());
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn checkout_draft_is_scoped_and_competing_review_cannot_duplicate_work(){
    let mut s=sample();
    let mut other=sample();
    let files=s.company_snapshot().unwrap().files;
    let mut req:J=serde_json::from_str(&files["draft.json"]).unwrap();
    req["ops"]=s.studio_draft("D1",1).unwrap()["ops"].clone();
    assert!(other.record_write(&req,true).is_err());
    assert!(other.record_simulate(&req).is_err());
    s.record_write(&req,true).unwrap();
    let another=s.follow_up_draft("D1",1).unwrap();
    s.record_write(&another,false).unwrap();
    assert_eq!(s.record_decide(1,true).unwrap_err().code,"stale_evidence");
    assert_eq!(s.record_watch().unwrap()["watches"]["follow_up"]["rows"][0]["evidence"]["confirmed"].as_array().unwrap().len(),1);
    assert_eq!(s.record_simulate(&req).unwrap_err().code,"stale_evidence");
}

#[test]
fn owner_setup_never_imports_tutorial_people_and_recomputes_on_each_new_deal(){
    let mut s=Store::memory(None).unwrap();
    assert!(s.save_deal(0,"Company","Taylor","Audit","12.20").is_err());
    assert_eq!(s.record_watch().unwrap()["at"],0);
    s.save_deal(0,"Company","Taylor","Audit","100").unwrap();
    s.save_deal(1,"","Chris","Setup","9000").unwrap();
    let page=s.record_watch().unwrap();
    let rows=&page["watches"]["follow_up"]["rows"];
    assert_eq!(rows.as_array().unwrap().len(),2);
    assert!(rows.as_array().unwrap().iter().all(|r|r["status"]=="missing"));
    assert!(!s.company_snapshot().unwrap().files.contains_key("records/contact/C1.json"));
    assert_eq!(s.record_query(&json!({"type":"organization"})).unwrap()["rows"][0]["fields"]["name"],"Company");
}

#[test]
fn invalid_watch_rolls_back_and_non_owners_cannot_install_rules(){
    let mut s=sample();
    let bad=json!({"at":1,"request_id":"another.rule","ops":[{"op":"watch","name":"bad","view":"next_steps","confirmed":"hints","reason":"Bad join"}]});
    assert!(s.record_write(&bad,false).is_err());
    let req=s.studio_draft("D1",1).unwrap();
    s.add_member("Owner",None).unwrap();
    s.add_member("Visitor",Some("viewer")).unwrap();
    s.act_as(Some("visitor"));
    assert_eq!(s.record_simulate(&req).unwrap_err().code,"not_allowed");
    assert_eq!(s.record_write(&bad,false).unwrap_err().code,"not_allowed");
    s.act_as(Some("missing"));
    assert!(s.company_snapshot().is_err());
    assert!(s.record_watch().is_err());
}

#[test]
fn arbitrary_workflow_and_transactional_rollback(){
    let mut s=Store::memory(None).unwrap();
    let req=json!({"at":0,"request_id":"ops","ops":[
        {"op":"define","type":"project","fields":{"name":"text"}},
        {"op":"define","type":"assignment","fields":{"project":{"ref":"project"},"active":"bool"}},
        {"op":"view","name":"staffing","description":"Project staffing","query":{"type":"project","select":["name"],"include":{"active":{"type":"assignment","field":"project","where":{"active":true}}}}},
        {"op":"watch","name":"staffed","view":"staffing","confirmed":"active","reason":"A project needs an active assignment."},
        {"op":"put","type":"project","id":"P1","version":0,"fields":{"name":"Pilot"}}
    ]});
    s.record_write(&req,false).unwrap();
    let before=s.record_watch().unwrap();
    assert_eq!(before["watches"]["staffed"]["rows"][0]["status"],"missing");
    let mut req=json!({"at":1,"request_id":"staff","ops":[
        {"op":"put","type":"assignment","id":"A1","version":0,"fields":{"project":"P1","active":true}},
        {"op":"put","type":"assignment","id":"A2","version":0,"fields":{"project":"NO","active":true}}
    ]});
    assert!(s.record_write(&req,false).is_err());
    assert_eq!(s.record_watch().unwrap(),before);
    req["ops"].as_array_mut().unwrap().pop();
    s.record_write(&req,false).unwrap();
    assert_eq!(s.record_watch().unwrap()["watches"]["staffed"]["rows"][0]["status"],"covered");
}

#[test]
fn related_files_share_one_revision_and_restore_is_reviewed(){
    let mut s=sample();
    let snap=s.company_snapshot().unwrap();
    let paths=["records/task/T2.json","links/task/T2.json","schema/task.json","views/next_steps.json",
        "workflows/follow_up.json","watches/follow_up.json","skills/review/SKILL.md","manifest.json"];
    let bundle=s.workspace_batch(&json!({"at":1,"world_revision":snap.world_revision,"paths":paths})).unwrap();
    for (i,path) in paths.iter().enumerate(){
        assert_eq!(bundle["files"][i]["content"],snap.files[*path],"{path}");
    }
    for bad in [json!({"paths":["../x"]}), json!({"paths":["/etc/passwd"]}),json!({"paths":["records/task/T2.json","/records/task/T2.json"]}),
        json!({"paths":["links/task/T2.json"],"at":0}),json!({"paths":["schema/task.json"],"world_revision":999})]{
        assert!(s.workspace_batch(&bad).is_err());
    }
    assert!(s.restore_draft(1).is_err());
    let change=s.studio_draft("D2",1).unwrap();
    s.record_write(&change,false).unwrap();
    let changes=s.workspace_changes(1).unwrap();
    assert_eq!(changes["cursor"],2);
    assert!(changes["paths"].as_array().unwrap().contains(&json!("links/deal/D2.json")));
    assert!(changes["paths"].as_array().unwrap().contains(&json!("records/task/T2.json")));
    assert!(s.workspace_batch(&json!({"paths":paths,"at":1})).is_err());
    let undo=s.restore_draft(2).unwrap();
    assert_eq!(s.record_simulate(&undo).unwrap()["after"]["follow_up"]["rows"][1]["status"],"ambiguous");
    let proposal=s.record_write(&undo,true).unwrap();
    assert_eq!(s.record_cursor().unwrap(),2);
    s.record_decide(proposal["proposal"].as_i64().unwrap(),true).unwrap();
    assert_eq!(s.record_cursor().unwrap(),3);
    assert!(s.restore_draft(2).is_err());
    assert_eq!(s.record_watch().unwrap()["watches"]["follow_up"]["rows"][1]["status"],"ambiguous");
}

#[test]
fn viewer_can_read_but_cannot_propose_a_restore(){
    let mut s=sample();
    let change=s.studio_draft("D2",1).unwrap();
    s.record_write(&change,false).unwrap();
    s.add_member("Owner",None).unwrap();
    let viewer=s.add_member("Read only",Some("viewer")).unwrap();
    s.act_as(Some(&viewer.id));
    assert!(s.workspace_batch(&json!({"paths":["schema/task.json"]})).is_ok());
    assert!(s.restore_draft(2).is_err());
    s.act_as(Some("removed"));
    assert!(s.workspace_changes(0).is_err());
    assert!(s.workspace_batch(&json!({"paths":["records/task/T2.json"]})).is_err());
}

#[test]
fn automatic_followups_respect_evidence_and_pause(){
    let mut s=sample();
    assert_eq!(s.sales_workflow().unwrap()["enabled"],false);
    assert!(s.set_sales_workflow(0,true).is_err());
    s.set_sales_workflow(1,true).unwrap();
    assert_eq!(s.sales_workflow().unwrap()["deal"],"D1");
    let proposal=s.record_reviews().unwrap()["pending"][0].clone();
    assert_eq!(proposal["effects"][0]["after"]["deal"],"D1");
    let manual=s.follow_up_draft("D1",1).unwrap();
    s.record_simulate(&manual).unwrap();
    assert_eq!(s.sales_workflow().unwrap()["proposal"],1);
    s.record_write(&manual,false).unwrap();
    assert!(!s.has_record_reviews());
    assert!(s.record_decide(1,true).is_err());
    assert_eq!(s.record_cursor().unwrap(),2);
    // D2 is ambiguous and D3 already has a task.
    assert!(s.sales_workflow().unwrap()["proposal"].is_null());
    let mut s=sample();
    s.set_sales_workflow(1,true).unwrap();
    s.set_sales_workflow(1,false).unwrap();
    assert!(!s.has_record_reviews());
    assert!(s.record_decide(1,true).is_err());
    assert_eq!(s.record_cursor().unwrap(),1);
}

#[test]
fn automatic_followups_persist_and_advance_one_at_a_time(){
    let dir=std::env::temp_dir().join(format!("sales-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&dir).unwrap();
    let path=dir.join("sample.db");
    {
        let mut s=Store::open(&path,None).unwrap();
        s.save_deal(0,"Agency","Morgan","Website","50").unwrap();
        s.set_sales_workflow(1,true).unwrap();
        s.save_deal(1,"","Sam","Brand","20").unwrap();
        assert_eq!(s.record_reviews().unwrap()["pending"].as_array().unwrap().len(),1);
        s.record_decide(1,false).unwrap();
        assert_eq!(s.record_cursor().unwrap(),2);
    }
    {
        let mut s=Store::open(&path,None).unwrap();
        assert_eq!(s.sales_workflow().unwrap()["proposal"],2);
        assert_eq!(s.record_reviews().unwrap()["pending"][0]["effects"][0]["after"]["title"],"Follow up on Brand");
        s.record_decide(2,true).unwrap();
        s.record_decide(2,true).unwrap();
        assert_eq!(s.record_cursor().unwrap(),3);
        assert!(!s.has_record_reviews());
        s.save_deal(3,"","Jo","Campaign","80").unwrap();
        assert_eq!(s.sales_workflow().unwrap()["proposal"],3);
        assert_eq!(s.record_reviews().unwrap()["pending"][0]["effects"][0]["after"]["title"],"Follow up on Campaign");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sales_automation_requires_a_current_owner(){
    let mut s=sample();
    let first=s.add_member("Owner",None).unwrap();
    let other=s.add_member("Colleague",Some("builder")).unwrap();
    s.act_as(Some(&other.id));
    assert!(s.set_sales_workflow(1,true).is_err());
    s.act_as(Some(&first.id));
    s.set_sales_workflow(1,true).unwrap();
    s.set_role(&other.id,"owner").unwrap();
    s.act_as(Some(&other.id));
    s.set_role(&first.id,"builder").unwrap();
    assert!(s.record_decide(1,true).is_err());
    assert_eq!(s.record_cursor().unwrap(),1);
    assert!(!s.has_record_reviews());
}

#[test]
fn time_entries_are_simulated_and_concurrent_entries_require_review(){
    use medium_store::records::Area;
    let mut s=Store::memory(None).unwrap();
    s.save_work(0,Area::Projects,["Studio","Alex","Launch","10"]).unwrap();
    s.enable_hours(1).unwrap();
    let current=|s:&Store|s.record_watch().unwrap()["watches"]["scope"]["rows"][0].clone();
    let id=current(&s)["id"].as_str().unwrap().to_string();
    let a=s.hours_draft(2,&id,10).unwrap();
    let b=s.hours_draft(2,&id,2).unwrap();
    assert_eq!(s.record_simulate(&a).unwrap()["after"]["scope"]["rows"][0]["status"],"at_limit");
    assert_eq!(current(&s)["status"],"within");
    s.record_write(&a,true).unwrap();
    s.record_write(&b,true).unwrap();
    s.record_decide(1,true).unwrap();
    assert_eq!(s.record_decide(2,true).unwrap_err().code,"stale_evidence");
    let b=s.hours_draft(3,&id,2).unwrap();
    s.record_write(&b,true).unwrap();
    s.record_decide(3,true).unwrap();
    assert_eq!(current(&s)["status"],"over");
    assert_eq!(current(&s)["remaining"],-2.0);
    assert_eq!(current(&s)["evidence"]["entries"].as_array().unwrap().len(),2);
}

#[test]
fn test_connector_reconciles_after_restart_and_preserves_conflicts(){
    let dir=std::env::temp_dir().join(format!("receipt-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&dir).unwrap();
    let path=dir.join("world.db");
    let folder=dir.join("Test receipts");
    {
        let mut s=Store::open(&path,None).unwrap();
        s.initialize_studio().unwrap();
        let req=s.follow_up_draft("D1",1).unwrap();
        s.record_write(&req,true).unwrap();
        assert!(s.deliver_test_receipt(1).is_err());
        s.approve_to_test_folder(1).unwrap();
        assert_eq!(s.test_receipts().unwrap()[0]["status"],"pending");
        std::fs::write(&folder,"blocked").unwrap();
        assert!(s.deliver_test_receipt(1).is_err());
        assert_eq!(s.record_cursor().unwrap(),2);
        std::fs::remove_file(&folder).unwrap();
    }
    let mut s=Store::open(&path,None).unwrap();
    let first=s.deliver_test_receipt(1).unwrap();
    let file=folder.join(first["file"].as_str().unwrap());
    assert!(!std::fs::read_to_string(&file).unwrap().contains("Packaging"));
    drop(s);
    // Crash after publication, before confirmation.
    rusqlite::Connection::open(&path).unwrap().execute("UPDATE test_outbox SET status='checking',receipt=NULL",[]).unwrap();
    s=Store::open(&path,None).unwrap();
    assert_eq!(s.deliver_test_receipt(1).unwrap(),first);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(),1);
    std::fs::write(&file,"different").unwrap();
    assert!(s.deliver_test_receipt(1).is_err());
    assert_eq!(std::fs::read_to_string(file).unwrap(),"different");
    assert_eq!(s.test_receipts().unwrap()[0]["status"],"needs_review");
    s.add_member("Owner",None).unwrap();
    let viewer=s.add_member("Viewer",Some("viewer")).unwrap();
    s.act_as(Some(&viewer.id));
    assert!(s.deliver_test_receipt(1).is_err());
    assert!(s.test_receipts().is_err());
    drop(s);
    std::fs::remove_dir_all(dir).unwrap();
}
