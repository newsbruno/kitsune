//! Presence, proposals and the `ask` policy.
use medium_store::Store;
use serde_json::json;

fn fixture() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/fixtures/prototype-world.json")).unwrap()
}
fn patch(author: &str, base: i64, value: i64) -> serde_json::Value {
    json!({"base": base, "author": author, "ops": [{"op": "patch", "space": "plan", "id": "hires", "fields": {"value": value}}]})
}

#[test]
fn a_protected_space_turns_agent_commits_into_proposals() {
    let mut s = Store::memory(Some(&fixture())).unwrap();
    s.set_policy("plan", "ask").unwrap();
    // the agent's batch is validated but held
    let held = s.commit(&patch("claude", 0, 5)).unwrap();
    assert_eq!((held.revision, held.proposal), (0, Some(1)));
    assert_eq!(s.head().unwrap(), 0);
    // an invalid batch is refused outright, never queued
    assert!(s.commit(&json!({"base": 0, "author": "claude", "ops": [{"op": "patch", "space": "plan", "id": "hires", "fields": {"nope": 1}}]})).is_err());
    assert_eq!(s.proposals("pending").unwrap().len(), 1);
    // other spaces stay open to the agent; the person is never held
    assert!(s.commit(&json!({"base": 0, "author": "claude", "ops": [{"op": "activate", "space": "studio", "id": "step0_label"}]})).unwrap().proposal.is_none());
    assert!(s.commit(&patch("human", 1, 3)).unwrap().proposal.is_none());
    // accepting applies it under the agent's name on top of what happened since
    let done = s.decide(1, true).unwrap().unwrap();
    assert_eq!(done.revision, 3);
    let (who, note) = s.history(1).unwrap().into_iter().map(|(_, a, n, _)| (a, n)).next().unwrap();
    assert_eq!(who, "claude");
    assert!(note.ends_with("(accepted)"));
    assert!(s.decide(1, true).is_err(), "a proposal is decided once");
    // rejection leaves the world alone
    let id = s.commit(&patch("codex", 3, 9)).unwrap().proposal.unwrap();
    assert!(s.decide(id, false).unwrap().is_none());
    assert_eq!(s.head().unwrap(), 3);
    // an explicit proposal works in an open space too
    s.set_policy("plan", "open").unwrap();
    let mut req = patch("claude", 3, 4);
    req["propose"] = json!(true);
    assert!(s.commit(&req).unwrap().proposal.is_some());
    // a restore by an agent is held while anything is protected
    s.set_policy("origin", "ask").unwrap();
    assert!(s.commit(&json!({"base": 3, "author": "claude", "ops": [{"op": "restore", "revision": 0}]})).unwrap().proposal.is_some());
}

#[test]
fn a_proposal_that_no_longer_applies_goes_stale() {
    let mut s = Store::memory(Some(&fixture())).unwrap();
    let mut req = json!({"base": 0, "author": "claude", "ops": [{"op": "create", "space": "plan", "id": "note", "node": {"kind": "text", "text": "a"}}]});
    req["propose"] = json!(true);
    let id = s.commit(&req).unwrap().proposal.unwrap();
    s.commit(&json!({"base": 0, "author": "human", "ops": [{"op": "create", "space": "plan", "id": "note", "node": {"kind": "text", "text": "mine"}}]})).unwrap();
    assert_eq!(s.decide(id, true).unwrap_err().code, "stale_proposal");
    assert!(s.proposals("pending").unwrap().is_empty());
}

#[test]
fn presence_follows_the_last_thing_an_author_touched() {
    let mut s = Store::memory(Some(&fixture())).unwrap();
    s.announce("claude", "plan", None, "reading the model").unwrap();
    assert_eq!(s.presence(60.0).unwrap()[0].intent, "reading the model");
    s.commit(&patch("claude", 0, 4)).unwrap();
    s.commit(&json!({"base": 1, "author": "claude", "ops": [{"op": "patch", "space": "plan", "id": "amount", "fields": {"size": 40}}]})).unwrap();
    let p = &s.presence(60.0).unwrap()[0];
    assert_eq!((p.author.as_str(), p.space.as_str()), ("claude", "plan"));
    assert!(p.x > 515.0 && p.y > 240.0, "cursor sits on the entity: {p:?}");
    assert!(s.presence(0.0).unwrap().is_empty() || s.presence(-1.0).unwrap().is_empty());
}

#[test]
fn a_granted_file_flows_into_the_world_and_nothing_else_does() {
    let dir = std::env::temp_dir().join(format!("medium-port-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sales.csv");
    std::fs::write(&file, "month,revenue\nJan,100\nFeb,\"1,250\"\n").unwrap();
    let mut s = Store::memory(Some(&fixture())).unwrap();
    s.commit(&json!({"base": 0, "author": "codex", "ops": [
        {"op": "create", "space": "plan", "id": "rows", "node": {"kind": "state", "source": "sales", "value": ["list"]}},
        {"op": "create", "space": "plan", "id": "other", "node": {"kind": "state", "source": "secrets", "value": "untouched"}}]})).unwrap();
    // before the person grants anything, a named source is just a name
    assert_eq!(s.refresh_ports().unwrap(), 0);
    s.grant("sales", &file).unwrap();
    assert_eq!(s.refresh_ports().unwrap(), 1);
    let rows = s.read().unwrap().1.space("plan").unwrap()["rows"]["value"].clone();
    assert_eq!(rows, json!(["list", ["list", "month", "revenue"], ["list", "Jan", 100.0], ["list", "Feb", 1250.0]]));
    assert_eq!(s.read().unwrap().1.space("plan").unwrap()["other"]["value"], json!("untouched"));
    assert_eq!(s.refresh_ports().unwrap(), 0, "unchanged file, no new revision");
    // the file changes; the world follows, under the reserved author
    std::fs::write(&file, "month,revenue\nJan,100\n").unwrap();
    assert_eq!(s.refresh_ports().unwrap(), 1);
    assert_eq!(s.history(1).unwrap()[0].1, "data");
    // nobody can pose as that author, and a protected space still accepts granted data
    assert!(s.commit(&json!({"base": 3, "author": "data", "ops": [{"op": "space", "space": "x"}]})).is_err());
    s.set_policy("plan", "ask").unwrap();
    std::fs::write(&file, "month,revenue\nMar,7\n").unwrap();
    assert_eq!(s.refresh_ports().unwrap(), 1);
    assert!(s.proposals("pending").unwrap().is_empty());
    s.revoke("sales").unwrap();
    assert_eq!(s.refresh_ports().unwrap(), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_step_lands_in_the_activity_stream() {
    let mut s = Store::memory(Some(&fixture())).unwrap();
    s.announce("codex", "plan", None, "adding a reserve").unwrap();
    s.note_activity("plan", "reading plan");
    s.note_activity("plan", "reading plan"); // an immediate repeat is dropped
    s.commit(&json!({"base": 0, "author": "codex", "ops": [
        {"op": "create", "space": "plan", "id": "reserve", "node": {"kind": "state", "value": 1}},
        {"op": "create", "space": "plan", "id": "reserve_t", "node": {"kind": "text", "text": "Reserve"}},
        {"op": "patch", "space": "plan", "id": "hires", "fields": {"value": 3}}]})).unwrap();
    s.commit(&patch("human", 1, 4)).unwrap(); // the person's own edits are not narrated
    let lines: Vec<(String, String, String)> = s.activity(10).into_iter().map(|r| (r.2, r.3, r.5)).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!((lines[0].0.as_str(), lines[0].1.as_str(), lines[0].2.as_str()), ("codex", "intent", "adding a reserve"));
    assert_eq!((lines[1].0.as_str(), lines[1].1.as_str()), ("codex", "read"));
    assert_eq!(lines[2].1, "built");
    assert!(lines[2].2.starts_with("+2 objects, 1 changed in plan · ") && lines[2].2.ends_with(" ms"), "{}", lines[2].2);
}

#[test]
fn agents_coordinate_on_the_board_and_the_engine_holds_them_to_it() {
    let mut s = Store::memory(Some(&fixture())).unwrap();
    s.commit(&json!({"base": 0, "author": "codex", "ops": [{"op": "space", "space": "crm"},
        {"op": "create", "space": "crm", "id": "data", "node": {"kind": "group"}},
        {"op": "create", "space": "crm", "id": "ui", "node": {"kind": "group"}}]})).unwrap();
    // codex takes the data, claude the screens
    s.tell("codex", "claim", "crm/data", None).unwrap();
    s.tell("claude", "claim", "crm/ui", None).unwrap();
    assert_eq!(s.tell("claude", "claim", "crm/data", None).unwrap_err().code, "claimed");
    assert_eq!(s.tell("claude", "claim", "crm", None).unwrap_err().code, "claimed", "a whole-space claim would swallow codex's part");
    // claude says exactly what it needs, as a shape
    let row = json!(["row", ["name", "text"], ["value", "number"]]);
    let need = s.tell("claude", "need", "crm/deals", Some(&json!(["list", row]))).unwrap();
    assert!(s.signals(true).iter().any(|x| x.id == need && x.status == "open"));
    // claude may not build inside codex's part; codex may not build inside claude's
    let into = |who: &str, base: i64, id: &str, group: &str| json!({"base": base, "author": who, "ops": [{"op": "create", "space": "crm", "id": id, "node": {"kind": "state", "in": group, "value": 1}}]});
    assert_eq!(s.commit(&into("claude", 1, "x", "data")).unwrap_err().code, "claimed");
    assert_eq!(s.commit(&into("codex", 1, "y", "ui")).unwrap_err().code, "claimed");
    // a wrong-shaped answer does not meet the need; the right one does, at once
    s.commit(&json!({"base": 1, "author": "codex", "ops": [{"op": "create", "space": "crm", "id": "deals", "node": {"kind": "state", "in": "data", "value": ["list", ["list", "Acme", "big"]]}}]})).unwrap();
    assert!(s.signals(true).iter().any(|x| x.id == need), "a list of the wrong rows is not what was asked for");
    s.commit(&json!({"base": 2, "author": "codex", "ops": [{"op": "patch", "space": "crm", "id": "deals", "fields": {"value": ["list", ["list", "Acme", 1200]], "shape": ["list", row]}}]})).unwrap();
    assert!(!s.signals(true).iter().any(|x| x.id == need), "met the moment the world satisfies it");
    assert!(s.activity(20).iter().any(|r| r.3 == "met"));
    // from now on the contract protects claude's screens from a careless change to the data
    assert_eq!(s.commit(&json!({"base": 3, "author": "codex", "ops": [{"op": "patch", "space": "crm", "id": "deals", "fields": {"value": ["list", ["list", "Acme", "1,200"]]}}]})).unwrap_err().code, "contract");
    // the person is never held back by a claim
    assert!(s.commit(&into("human", 3, "z", "data")).is_ok());
    // releasing lets others in
    s.tell("codex", "release", "crm/data", None).unwrap();
    assert!(s.commit(&into("claude", 4, "w", "data")).is_ok());
    assert!(s.tell("human", "claim", "crm", None).is_err(), "the board is for agents");
}
