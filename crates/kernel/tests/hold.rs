//! A person's choice over a value that is worked out holds until what it was worked out from changes.
use medium_kernel::{World, apply_batch, project};
use serde_json::{Value as J, json};

fn desk() -> World {
    let ops = vec![
        json!({"op": "space", "space": "a"}),
        json!({"op": "create", "space": "a", "id": "tickets", "node": {"kind": "state", "shape": ["list", ["row", ["id", "text"], ["subject", "text"], ["status", "number"]]], "value": ["list", ["list", "t1", "Login", 0], ["list", "t2", "Invoice", 0], ["list", "t3", "Export", 2]]}}),
        json!({"op": "create", "space": "a", "id": "open", "node": {"kind": "state", "value": "t1"}}),
        json!({"op": "create", "space": "a", "id": "at", "node": {"kind": "state", "value": ["find", ["@", "tickets", "value"], "t", ["eq", ["get", ["var", "t"], 0], ["@", "open", "value"]]]}}),
        json!({"op": "create", "space": "a", "id": "status", "node": {"kind": "state", "value": ["get", ["get", ["@", "tickets", "value"], ["@", "at", "value"]], 2]}}),
        json!({"op": "create", "space": "a", "id": "subject", "node": {"kind": "state", "value": ["get", ["get", ["@", "tickets", "value"], ["@", "at", "value"]], 1]}}),
        json!({"op": "create", "space": "a", "id": "solved", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["set", "status", 2]}}),
        json!({"op": "create", "space": "a", "id": "waiting", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["set", "status", 1]}}),
        json!({"op": "create", "space": "a", "id": "second", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["set", "open", "t2"]}}),
        json!({"op": "create", "space": "a", "id": "save", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["set", "tickets", ["put", ["@", "tickets", "value"], ["@", "at", "value"], ["list", ["@", "open", "value"], ["@", "subject", "value"], ["@", "status", "value"]]]]}}),
    ];
    let (w, faults) = apply_batch(&World::empty(), &ops).unwrap();
    assert!(faults.is_empty(), "{faults:?}");
    w
}

fn step(w: &World, ops: &[J]) -> World {
    let (w, faults) = apply_batch(w, ops).unwrap();
    assert!(faults.is_empty(), "{faults:?}");
    w
}
fn press(w: &World, id: &str) -> World {
    step(w, &[json!({"op": "activate", "space": "a", "id": id})])
}
fn shows(w: &World, id: &str) -> J {
    project(w.space("a").unwrap(), &w.library, 0.0).unwrap().get(id, "value").unwrap().to_json()
}

#[test]
fn a_choice_made_for_one_record_never_reaches_the_next() {
    let w = press(&desk(), "solved");
    assert_eq!(shows(&w, "status"), json!(2));
    // the next ticket has the same status as the first had, which is where comparing the status alone fails
    let next = press(&w, "second");
    assert_eq!(shows(&next, "status"), json!(0));
    // saving it therefore leaves it as it was
    let saved = press(&next, "save");
    assert_eq!(shows(&saved, "tickets")[1], json!(["t2", "Invoice", 0]));
}

#[test]
fn a_choice_holds_can_be_changed_and_is_saved() {
    let w = press(&press(&desk(), "solved"), "waiting");
    assert_eq!(shows(&w, "status"), json!(1));
    let w = press(&w, "save");
    assert_eq!(shows(&w, "tickets")[0], json!(["t1", "Login", 1]));
    assert_eq!(shows(&w, "status"), json!(1));
    // the formula did not grow with every choice
    let mut many = w.clone();
    for _ in 0..6 {
        many = press(&press(&many, "solved"), "waiting");
    }
    assert!(many.space("a").unwrap()["status"].to_string().len() < 700);
}

#[test]
fn what_is_typed_holds_the_same_way_and_a_builder_still_replaces_a_formula() {
    let typed = json!({"op": "patch", "space": "a", "id": "subject", "fields": {"value": "Cannot log in"}, "hold": true});
    let w = step(&desk(), &[typed]);
    assert_eq!(shows(&w, "subject"), json!("Cannot log in"));
    assert_eq!(shows(&press(&w, "save"), "tickets")[0][1], json!("Cannot log in"));
    assert_eq!(shows(&press(&w, "second"), "subject"), json!("Invoice"));
    let set = step(&desk(), &[json!({"op": "patch", "space": "a", "id": "subject", "fields": {"value": "Fixed"}})]);
    assert_eq!(set.space("a").unwrap()["subject"]["value"], json!("Fixed"));
    // plain data is stored as plain data
    assert_eq!(press(&desk(), "second").space("a").unwrap()["open"]["value"], json!("t2"));
}

#[test]
fn a_choice_follows_the_open_record_when_a_row_says_which_is_open() {
    // the open ticket is one field of a row of things on screen, beside a filter
    let ops = vec![
        json!({"op": "create", "space": "a", "id": "ui", "node": {"kind": "state", "shape": ["row", ["filter", "text"], ["open", "text"]], "value": ["list", "", "t1"]}}),
        json!({"op": "create", "space": "a", "id": "level", "node": {"kind": "state", "value": ["get", ["get", ["filter", ["@", "tickets", "value"], "t", ["eq", ["get", ["var", "t"], 0], ["get", ["@", "ui", "value"], 1]]], 0, ["list"]], 2, 0]}}),
        json!({"op": "create", "space": "a", "id": "raise", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["set", "level", 2]}}),
        json!({"op": "create", "space": "a", "id": "other", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["set", "ui", ["put", ["@", "ui", "value"], 1, "t2"]]}}),
        json!({"op": "create", "space": "a", "id": "search", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["set", "ui", ["put", ["@", "ui", "value"], 0, "log"]]}}),
    ];
    let w = press(&step(&desk(), &ops), "raise");
    // a filter beside it leaves the choice alone; another ticket with the same level does not keep it
    assert_eq!(shows(&press(&w, "search"), "level"), json!(2));
    assert_eq!(shows(&press(&w, "other"), "level"), json!(0));
}

#[test]
fn what_one_action_opens_and_sets_belongs_together() {
    let both = |id: &str, a: J, b: J| json!({"op": "create", "space": "a", "id": id, "node": {"kind": "rect", "w": 9, "h": 9, "action": ["do", a, b]}});
    let w = step(&desk(), &[both("ab", json!(["set", "subject", "New"]), json!(["set", "open", "t2"])), both("ba", json!(["set", "open", "t2"]), json!(["set", "subject", "New"]))]);
    for id in ["ab", "ba"] {
        assert_eq!(shows(&press(&w, id), "subject"), json!("New"));
    }
}
