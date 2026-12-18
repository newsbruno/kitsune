use medium_store::Store;
use serde_json::{json, Value as J};

fn fixture() -> J {
    serde_json::from_str(include_str!("../../../demo/studio-records.json")).unwrap()
}

fn studio() -> Store {
    let mut db = Store::memory(None).unwrap();
    db.record_write(&fixture(), false).unwrap();
    db
}

fn task(request: &str, id: &str, deal: &str, contact: &str) -> J {
    json!({"request_id": request, "at": 1, "ops": [
        {"op": "put", "type": "task", "id": id, "version": 0,
         "fields": {"title": "Confirm decision", "contact": contact, "deal": deal, "done": false}}
    ]})
}

fn review(db: &Store) -> J {
    db.record_query(&json!({"view": "next_steps"})).unwrap()
}

#[test]
fn evidence_preserves_uncertainty_and_skips_closed_deals() {
    let db = studio();
    let page = review(&db);
    let rows = page["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["related"], json!({"confirmed": [], "hints": []}));
    assert_eq!(rows[1]["related"], json!({"confirmed": [], "hints": ["T2"]}));
    assert_eq!(rows[2]["related"], json!({"confirmed": ["T3"], "hints": ["T2"]}));
    assert_eq!(rows[0]["fields"], json!({"title": "Packaging", "cents": 950000}));
    assert_eq!(db.record_query(&json!({"type": "deal", "where": {"typo": false}})).unwrap_err().code, "invalid_record");
}

#[test]
fn previews_are_isolated_and_decisions_idempotent() {
    let mut db = studio();
    let request = task("proposal", "T4", "D1", "C1");
    let preview = db.record_write(&request, true).unwrap();
    assert_eq!(db.record_write(&request, true).unwrap(), preview);
    assert_eq!(review(&db)["at"], 1);
    assert_eq!(review(&db)["rows"][0]["related"]["confirmed"], json!([]));
    db.record_write(&task("unrelated", "T5", "D4", "C3"), false).unwrap();
    let receipt = db.record_decide(1, true).unwrap();
    assert_eq!(db.record_decide(1, true).unwrap(), receipt);
    assert_eq!(db.record_decide(1, false).unwrap_err().code, "closed_proposal");
    assert_eq!(review(&db)["rows"][0]["related"]["confirmed"], json!(["T4"]));
    assert_eq!(db.record_changes(1).unwrap()["events"].as_array().unwrap().len(), 2);
}

#[test]
fn reject_never_changes_business_records() {
    let mut db = studio();
    let before = review(&db);
    db.record_write(&task("proposal", "T4", "D1", "C1"), true).unwrap();
    db.record_decide(1, false).unwrap();
    assert_eq!(db.record_decide(1, true).unwrap_err().code, "closed_proposal");
    assert_eq!(review(&db), before);
}

#[test]
fn stale_evidence_is_caught_across_processes_and_restarts() {
    let file = std::env::temp_dir().join(format!("kitsune-records-{}-{}.db", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    {
        let mut owner = Store::open(&file, None).unwrap();
        owner.record_write(&fixture(), false).unwrap();
        owner.record_write(&task("proposal", "T4", "D1", "C1"), true).unwrap();
        let mut colleague = Store::open(&file, None).unwrap();
        colleague.record_write(&task("handled", "T5", "D1", "C1"), false).unwrap();
        assert_eq!(owner.record_decide(1, true).unwrap_err().code, "stale_evidence");
    }
    let reopened = Store::open(&file, None).unwrap();
    assert_eq!(review(&reopened)["rows"][0]["related"]["confirmed"], json!(["T5"]));
    assert_eq!(reopened.record_reviews().unwrap()["pending"], json!([]));
    drop(reopened);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn failed_batch_rolls_back_schema_rows_links_and_cursor() {
    let mut db = Store::memory(None).unwrap();
    let mut bad = fixture();
    bad["ops"][12]["fields"]["deal"] = json!("absent");
    assert_eq!(db.record_write(&bad, false).unwrap_err().code, "missing_reference");
    assert_eq!(db.record_schema().unwrap(), json!({"at": 0, "types": {}, "views": {}}));
    let receipt = db.record_write(&fixture(), false).unwrap();
    assert_eq!(db.record_write(&fixture(), false).unwrap(), receipt);
    let mut edit = task("edit", "T2", "D2", "C2");
    assert_eq!(db.record_write(&edit, false).unwrap_err().code, "record_conflict");
    edit["ops"][0]["version"] = json!(1);
    edit["ops"][0]["fields"]["done"] = json!("false");
    assert_eq!(db.record_write(&edit, false).unwrap_err().code, "invalid_record");
    edit["ops"][0]["fields"]["done"] = json!(false);
    db.record_write(&edit, false).unwrap();
    assert_eq!(review(&db)["rows"][1]["related"], json!({"confirmed": ["T2"], "hints": []}));
    assert_eq!(review(&db)["rows"][2]["related"]["hints"], json!([]));
}

#[test]
fn pagination_requires_the_same_snapshot() {
    let mut db = studio();
    let first = db.record_query(&json!({"view": "next_steps", "limit": 1})).unwrap();
    assert_eq!(first["next"], "D1");
    let next = json!({"view": "next_steps", "limit": 1, "at": first["at"], "after": first["next"]});
    assert_eq!(db.record_query(&next).unwrap()["rows"][0]["id"], "D2");
    db.record_write(&task("new", "T4", "D1", "C1"), false).unwrap();
    assert_eq!(db.record_query(&next).unwrap_err().code, "stale_evidence");
}

#[test]
fn seats_enforce_decision_and_write_roles() {
    let mut db = studio();
    db.add_member("Owner", None).unwrap();
    db.add_member("Guest", Some("viewer")).unwrap();
    db.add_member("Builder", Some("builder")).unwrap();
    let req = task("next", "T4", "D1", "C1");
    db.act_as(Some("guest"));
    assert_eq!(db.record_write(&req, true).unwrap_err().code, "not_allowed");
    db.act_as(Some("builder"));
    assert_eq!(db.record_write(&req, false).unwrap_err().code, "not_allowed");
    db.record_write(&req, true).unwrap();
    assert_eq!(db.record_decide(1, true).unwrap_err().code, "not_allowed");
    db.act_as(Some("missing"));
    assert_eq!(db.record_schema().unwrap_err().code, "not_allowed");
}

#[test]
fn removing_or_restoring_a_space_preserves_records() {
    let mut db = studio();
    db.commit(&json!({"author": "builder", "base": 0, "ops": [
        {"op": "space", "space": "desk"},
        {"op": "create", "space": "desk", "id": "rows", "node": {"kind": "state", "source": "records.next_steps", "value": ["list"]}}
    ]})).unwrap();
    let (seen, projection) = db.read_projected().unwrap();
    assert_eq!(projection.spaces["desk"]["rows"]["value"][1][2], "Packaging");
    assert_eq!(db.head().unwrap(), seen);
    assert_eq!(db.read().unwrap().1.spaces["desk"]["rows"]["value"], json!(["list"]));
    db.refresh_company().unwrap();
    let (base, world) = db.read().unwrap();
    assert_eq!(world.spaces["desk"]["rows"]["value"][1], json!(["list", "D1", "Packaging", 950000, ["list"], ["list"]]));
    db.commit(&json!({"author": "builder", "base": base, "ops": [{"op": "remove", "space": "desk"}]})).unwrap();
    db.record_write(&task("assigned", "T4", "D1", "C1"), false).unwrap();
    db.commit(&json!({"author": "builder", "base": db.head().unwrap(), "ops": [{"op": "restore", "revision": base}]})).unwrap();
    db.refresh_company().unwrap();
    assert_eq!(db.read().unwrap().1.spaces["desk"]["rows"]["value"][1][4], json!(["list", "T4"]));
    assert_eq!(review(&db)["at"], 2);
}

#[test]
fn explicit_import_is_revision_bound_repeatable_and_non_destructive() {
    let mut db = Store::memory(None).unwrap();
    db.commit(&json!({"author": "test", "base": 0, "ops": [
        {"op": "space", "space": "legacy"},
        {"op": "create", "space": "legacy", "id": "clients", "node": {"kind": "state",
         "shape": ["list", ["row", ["name", "text"], ["id", "text"]]],
         "value": ["list", ["list", "Morgan", "C2"]]}}
    ]})).unwrap();
    let mut req = json!({"request_id": "import.clients", "at": 0, "ops": [
        {"op": "define", "type": "contact", "fields": {"name": "text"}},
        {"op": "import", "space": "legacy", "id": "clients", "type": "contact", "revision": 0}
    ]});
    assert_eq!(db.record_write(&req, false).unwrap_err().code, "conflict");
    req["ops"][1]["revision"] = json!(1);
    let receipt = db.record_write(&req, false).unwrap();
    assert_eq!(db.record_write(&req, false).unwrap(), receipt);
    assert_eq!(db.head().unwrap(), 1);
    db.commit(&json!({"base": 1, "author": "test", "ops": [{"op": "remove", "space": "legacy"}]})).unwrap();
    let rows = db.record_query(&json!({"type": "contact"})).unwrap();
    assert_eq!(rows["rows"][0]["fields"]["name"], "Morgan");
    assert_eq!(rows["rows"][0]["id"], "C2");
}

#[test]
fn revoked_builder_cannot_leave_an_approvable_write() {
    let mut db = studio();
    db.add_member("Owner", None).unwrap();
    db.add_member("Editor", Some("builder")).unwrap();
    db.act_as(Some("editor"));
    db.record_write(&task("proposed", "T4", "D1", "C1"), true).unwrap();
    db.act_as(Some("owner"));
    db.set_role("editor", "viewer").unwrap();
    assert_eq!(db.record_decide(1, true).unwrap_err().code, "not_allowed");
    assert_eq!(review(&db)["at"], 1);
}
