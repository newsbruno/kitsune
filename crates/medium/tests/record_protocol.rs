//! Fresh processes share the same durable records, irrespective of the agent transport.
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(path: &Path, args: &[&str], input: &str) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_medium"))
        .env("MEDIUM_DB", path)
        .env_remove("MEDIUM_SEAT")
        .env_remove("MEDIUM_SEED")
        .env_remove("MEDIUM_CALL_LOG")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    String::from_utf8(result.stdout).unwrap().lines()
        .map(|line| serde_json::from_str(line).unwrap()).collect()
}

#[test]
fn cli_and_mcp_agree_and_approval_stays_local() {
    let db = std::env::temp_dir().join(format!("kitsune-cli-{}-{}.db", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let seed = include_str!("../../../demo/studio-records.json");
    run(&db, &["write_records"], seed);
    let q = json!({"view":"next_steps"});
    let cli = run(&db, &["query"], &q.to_string());
    let proposal = json!({"at":1,"request_id":"approval","ops":[
        {"op":"put","type":"task","id":"T4","version":0,"fields":{
            "title":"Call","contact":"C1","deal":"D1","done":false
        }}
    ]});
    let mut messages = String::new();
    for (id, (name, arguments)) in [
        ("query", q.clone()), ("propose_records", proposal.clone()),
        ("record_decide", json!({"id":1,"decision":"accept"})), ("write_records", proposal),
    ].into_iter().enumerate() {
        let request = json!({"jsonrpc":"2.0","id":id+1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
        messages.push_str(&format!("{request}\n"));
    }
    let replies = run(&db, &["mcp"], &messages);
    let answer = |i: usize| serde_json::from_str::<Value>(replies[i]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(answer(0), cli[0]);
    assert_eq!(answer(1)["proposal"], 1);
    for i in [2, 3] {
        assert_eq!(replies[i]["result"]["isError"], true);
    }
    assert_eq!(run(&db, &["query"], &q.to_string()), cli);
    run(&db, &["record_decide","1","accept"], "");
    let result = run(&db, &["query"], &q.to_string());
    assert_eq!(result[0]["rows"][0]["related"]["confirmed"], json!(["T4"]));
    std::fs::remove_file(db).unwrap();
}

#[test]
fn edited_checkout_flows_through_owner_review() {
    let root=std::env::temp_dir().join(format!("kit-{}-{}",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&root).unwrap();
    let db=root.join("db");
    let dir=root.join("snapshot");
    let folder=dir.to_str().unwrap();
    run(&db,&["write_records"],include_str!("../../../demo/studio-records.json"));
    run(&db,&["checkout",folder],"");
    let file="records/task/T2.json";
    let mut op:Value=serde_json::from_slice(&std::fs::read(dir.join(file)).unwrap()).unwrap();
    op["fields"]["deal"]=json!("D2");
    std::fs::write(dir.join(file),op.to_string()).unwrap();
    let diff=run(&db,&["diff_files",folder,file],"");
    assert_eq!(diff[0]["changes"][0]["fields"],json!([{"field":"deal","before":null,"after":"D2"}]));
    assert_eq!(run(&db,&["preview_files",folder,file],"")[0]["simulation"],true);
    let proposal=run(&db,&["propose_files",folder,file],"");
    assert_eq!(proposal[0]["proposal"],1);
    assert_eq!(run(&db,&["propose_files",folder,file],""),proposal);
    assert_eq!(run(&db,&["schema"],"")[0]["at"],1);
    run(&db,&["record_decide","1","accept"],"");
    let message=json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"workspace","arguments":{"path":file}}});
    let reply=run(&db,&["mcp"],&format!("{message}\n"));
    let response:Value=serde_json::from_str(reply[0]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let new:Value=serde_json::from_str(response["content"].as_str().unwrap()).unwrap();
    assert_eq!(new["fields"]["deal"],"D2");
    assert_eq!(new["version"],2);
    let batch=run(&db,&["workspace_batch",file,"links/task/T2.json"],"");
    assert_eq!(batch[0]["files"].as_array().unwrap().len(),2);
    let request=json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"workspace_batch",
        "arguments":{"at":2,"paths":[file,"links/task/T2.json"]}}});
    let mcp=run(&db,&["mcp"],&format!("{request}\n"));
    assert_eq!(serde_json::from_str::<Value>(mcp[0]["result"]["content"][0]["text"].as_str().unwrap()).unwrap(),batch[0]);
    assert_eq!(run(&db,&["workspace_changes","1"],"")[0]["cursor"],2);
    let restore=run(&db,&["restore_draft","2"],"");
    assert_eq!(restore[0]["preview"]["simulation"],true);
    assert_eq!(run(&db,&["schema"],"")[0]["at"],2);
    for args in [vec!["checkout",folder],vec!["preview_files",folder,"records/../draft.json"],vec!["preview_files",folder,file]] {
        let output=Command::new(env!("CARGO_BIN_EXE_medium")).env("MEDIUM_DB",&db).args(args).output().unwrap();
        assert!(!output.status.success());
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn project_scope_is_shared_but_test_delivery_stays_local(){
    let root=std::env::temp_dir().join(format!("kit-time-{}-{}",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&root).unwrap();
    let db=root.join("world.db");
    let seed=json!({"request_id":"demo","at":0,"ops":[
        {"op":"define","type":"project","fields":{"client":"text","title":"text","open":"bool","hours":"number"}},
        {"op":"put","type":"project","id":"P1","version":0,"fields":{"title":"Launch","client":"Alex","open":true,"hours":40}}
    ]});
    run(&db,&["write_records"],&seed.to_string());
    run(&db,&["enable_hours","1"],"");
    let cli=run(&db,&["hours_draft","2","P1","42"],"");
    let call=|name:&str,args:Value|{
        let req=json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}});
        run(&db,&["mcp"],&format!("{req}\n"))[0]["result"].clone()
    };
    let response=call("hours_draft",json!({"at":2,"project":"P1","hours":42}));
    let draft:Value=serde_json::from_str(response["content"][0]["text"].as_str().unwrap()).unwrap();
    let preview=|v:&Value|v["preview"]["after"]["scope"]["rows"][0]["remaining"].clone();
    assert_eq!(preview(&cli[0]),-2.0);
    assert_eq!(preview(&draft),preview(&cli[0]));
    assert_eq!(run(&db,&["watches"],"")[0]["at"],2);
    let proposed=call("propose_records",draft["request"].clone());
    assert_ne!(proposed["isError"],true);
    for name in ["record_decide","enable_hours","test_receipts","verify_receipt"]{
        assert_eq!(call(name,json!({"id":1,"decision":"accept-test","at":2}))["isError"],true);
    }
    assert!(run(&db,&["test_receipts"],"")[0].as_array().unwrap().is_empty());
    let decision=run(&db,&["record_decide","1","accept-test"],"");
    assert_eq!(decision[0]["test_result"]["status"],"delivered");
    assert_eq!(run(&db,&["verify_receipt","1"],"")[0],decision[0]["test_result"]);
    assert_eq!(run(&db,&["watches"],"")[0]["watches"]["scope"]["rows"][0]["status"],"over");
    assert_eq!(std::fs::read_dir(root.join("Test receipts")).unwrap().count(),1);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn calendar_needs_an_explicit_local_export(){
    let dir=std::env::temp_dir().join(format!("kit-calendar-{}-{}",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&dir).unwrap();
    let db=dir.join("db");
    run(&db,&["write_records"],include_str!("../../../demo/studio-records.json"));
    let preview=run(&db,&["calendar","1","T3"],"");
    assert_eq!(preview[0]["title"],"Confirm hosting plan");
    let msg=json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"calendar","arguments":{
        "at":1,"task":"T3","day":"2028-02-29"}}});
    assert_eq!(run(&db,&["mcp"],&format!("{msg}\n"))[0]["result"]["isError"],true);
    assert!(!dir.join("Calendar exports").exists());
    let file=run(&db,&["calendar","1","T3","2028-02-29"],"");
    let text=std::fs::read_to_string(file[0]["file"].as_str().unwrap()).unwrap();
    assert!(text.contains("SUMMARY:Confirm hosting plan\r\n"));
    assert!(!text.contains("ATTENDEE"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn app_adaptations_preview_approve_and_undo_across_processes() {
    let db = std::env::temp_dir().join(format!("kitsune-adapt-{}.db", std::process::id()));
    let mut store = medium_store::Store::memory(None).unwrap();
    let seed = json!({"base":0,"author":"builder","ops":[
        {"op":"space","space":"repairs"},
        {"op":"create","space":"repairs","id":"jobs","node":{"kind":"state","value":["list",["list","A","open"],["list","B","done"]]}},
        {"op":"create","space":"repairs","id":"caption","node":{"kind":"text","text":"Repairs","x":10,"y":10,"size":16}},
        {"op":"create","space":"repairs","id":"note","node":{"kind":"text","text":"Notes","x":10,"y":80}}
    ]});
    let request = json!({"base":1,"author":"builder","space":"repairs","id":"caption","text":"Open repairs",
        "count":{"source":"jobs","column":1,"equals":"open"}});
    store.commit(&seed).unwrap();
    for (key,value) in [("ops",json!([])),("text",json!(["run","worker"])),("id",json!("jobs")),
        ("count",json!({"source":"jobs","column":42,"equals":true})),("base",json!(0))] {
        let mut bad = request.clone();
        bad[key] = value;
        assert!(store.adapt(&bad).is_err());
    }
    assert!(store.proposals("pending").unwrap().is_empty());
    let mut disk=medium_store::Store::open(&db,None).unwrap();
    disk.commit(&seed).unwrap();
    let mut dry=request.clone();
    dry["preview"]=json!(true);
    let preview=run(&db,&["adapt"],&dry.to_string()).remove(0);
    assert_eq!(preview["before"],"Repairs");
    assert_eq!(preview["after"],"Open repairs · 1");
    assert!(disk.proposals("pending").unwrap().is_empty());
    let call=json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"adapt","arguments":request}});
    let reply=run(&db,&["mcp"],&format!("{call}\n"));
    let proposed:Value=serde_json::from_str(reply[0]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(proposed["proposal"],1);
    assert_eq!(disk.head().unwrap(),1);
    run(&db,&["decide","1","accept"],"");
    assert!(disk.decide(1,true).is_err());
    disk.commit(&json!({"base":2,"author":"builder","ops":[
        {"op":"patch","space":"repairs","id":"jobs","fields":{"value":["list",["list","A","open"],["list","B","open"]]}},
        {"op":"patch","space":"repairs","id":"note","fields":{"text":"Later edit"}}]})).unwrap();
    let undo=disk.adapt(&json!({"base":3,"author":"builder","undo":1})).unwrap();
    assert_eq!(undo["before"],"Open repairs · 2");
    disk.decide(2,true).unwrap();
    let nodes=&disk.read().unwrap().1.spaces["repairs"];
    assert_eq!(nodes["caption"]["text"],"Repairs");
    assert_eq!(nodes["note"]["text"],"Later edit");
    assert_eq!(nodes["jobs"]["value"][2][2],"open");
    assert!(disk.adapt(&json!({"base":4,"author":"builder","undo":1})).is_err());
    drop(disk);
    std::fs::remove_file(db).unwrap();
}

#[test]
fn owner_review_and_stale_adaptations() {
    let mut db=medium_store::Store::memory(None).unwrap();
    db.commit(&json!({"base":0,"author":"maker","ops":[
        {"op":"space","space":"stock"},
        {"op":"create","space":"stock","id":"caption","node":{"kind":"text","text":"Review"}}
    ]})).unwrap();
    let owner=db.add_member("Owner",None).unwrap();
    let builder=db.add_member("Maker",Some("builder")).unwrap();
    let request=json!({"base":1,"author":"maker","space":"stock","id":"caption","text":"Review low stock"});
    db.sit(&builder.id).unwrap();
    db.adapt(&request).unwrap();
    assert!(db.decide(1,true).is_err());
    db.sit(&owner.id).unwrap();
    db.decide(1,false).unwrap();
    assert_eq!(db.head().unwrap(),1);
    db.adapt(&request).unwrap();
    db.commit(&json!({"base":1,"author":"maker","ops":[
        {"op":"patch","space":"stock","id":"caption","fields":{"text":"Owner edit"}}]})).unwrap();
    assert!(matches!(db.decide(2,true),Err(e) if e.code=="stale_proposal"));
    assert!(db.proposals("pending").unwrap().is_empty());
    assert_eq!(db.read().unwrap().1.spaces["stock"]["caption"]["text"],"Owner edit");
}

fn rule_fixture() -> (medium_store::Store, Value) {
    let mut db = medium_store::Store::memory(None).unwrap();
    db.commit(&json!({"base":0,"author":"builder","ops":[
        {"op":"space","space":"billing"},
        {"op":"space","space":"collections"},
        {"op":"space","space":"sales"},
        {"op":"create","space":"billing","id":"tip","node":{"kind":"text","text":"Review invoices","size":16}},
        {"op":"create","space":"billing","id":"items","node":{"kind":"state","value":["list",
            ["list",800.15,"open"],["list",3000,"paid"],["list",199.85,"open"]]}}
    ]})).unwrap();
    let rule = json!({"base":1,"author":"builder","space":"billing","id":"tip","text":"Open",
        "sum":{"source":"items","amount":0,"column":1,"equals":"open"},
        "rule":{"at_least":1000,"above":"Review","below":"Plan","open_above":"collections","open_below":"sales"}});
    (db, rule)
}

#[test]
fn totals_switch_guidance_and_navigation_without_changing_records() {
    let (mut db, mut req) = rule_fixture();
    let cursor = db.record_cursor().unwrap();
    req["preview"] = json!(true);
    let dry = db.adapt(&req).unwrap();
    assert_eq!(dry["after"], "Open · 1,000.00 · Review → collections");
    assert_eq!(dry["rule"], req["rule"]);
    assert_eq!(db.head().unwrap(), 1);
    assert!(db.proposals("pending").unwrap().is_empty());
    req["preview"] = json!(false);
    let pid = db.adapt(&req).unwrap()["proposal"].as_i64().unwrap();
    db.decide(pid, true).unwrap();
    let route = |db: &medium_store::Store| {
        let (_, w) = db.read().unwrap();
        let p = medium_kernel::project(w.space("billing").unwrap(), &w.library, 0.).unwrap();
        let dest = p.destination(&p.resolved("tip").unwrap()["action"][1], &w.library).unwrap();
        (p.get("tip","text").unwrap().text(), dest)
    };
    assert_eq!(route(&db), ("Open · 1,000.00 · Review → collections".into(), "collections".into()));
    db.commit(&json!({"base":2,"author":"builder","ops":[{"op":"patch","space":"billing",
        "id":"items","fields":{"value":["list",["list",999.99,"open"]]}}]})).unwrap();
    assert_eq!(route(&db), ("Open · 999.99 · Plan → sales".into(), "sales".into()));
    let undo = db.adapt(&json!({"base":3,"author":"builder","undo":pid})).unwrap();
    db.decide(undo["proposal"].as_i64().unwrap(), true).unwrap();
    let n=&db.read().unwrap().1.spaces["billing"];
    assert_eq!(n["tip"],json!({"kind":"text","text":"Review invoices","size":16}));
    assert_eq!(n["items"]["value"][1][1],999.99);
    assert_eq!(db.record_cursor().unwrap(),cursor);
}

#[test]
fn rules_reject_bad_amounts_invalid_routes_and_custom_action_conflicts() {
    let (mut db, req) = rule_fixture();
    for (path,value) in [
        ("/rule/open_above",json!("missing")),("/rule/open_below",json!("billing")),
        ("/rule/above",json!(["run","worker"])),("/rule/at_least",json!(0.123)),
        ("/sum/amount",json!(1)),("/sum/amount",json!(10))
    ] {
        let mut bad=req.clone();
        *bad.pointer_mut(path).unwrap()=value;
        assert!(db.adapt(&bad).is_err(),"{path}");
    }
    let mut bad=req.clone();
    bad["count"]=json!({"source":"items"});
    assert!(db.adapt(&bad).is_err());
    bad.as_object_mut().unwrap().remove("count");
    bad["rule"].as_object_mut().unwrap().remove("open_below");
    assert!(db.adapt(&bad).is_err());
    assert!(db.proposals("pending").unwrap().is_empty());
    db.adapt(&req).unwrap();
    db.decide(1,true).unwrap();
    db.commit(&json!({"base":2,"author":"builder","ops":[{"op":"patch","space":"billing",
        "id":"tip","fields":{"action":["go","sales"]}}]})).unwrap();
    assert!(db.adapt(&json!({"base":3,"author":"builder","undo":1})).is_err());
}

#[test]
fn empty_totals_and_count_rules_need_no_navigation() {
    let (db, mut req) = rule_fixture();
    req["preview"]=json!(true);
    req["sum"]["equals"]=json!("cancelled");
    req["rule"]=json!({"at_least":1,"above":"Review","below":"All clear"});
    assert_eq!(db.adapt(&req).unwrap()["after"],"Open · 0.00 · All clear");
    req.as_object_mut().unwrap().remove("sum");
    req["count"]=json!({"source":"items"});
    assert_eq!(db.adapt(&req).unwrap()["after"],"Open · 3 · Review");
}
