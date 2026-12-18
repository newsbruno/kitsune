use medium_store::Store;
use serde_json::{Value as J, json};
const SEED: &str = include_str!("../../../worlds/initial.json");

fn click(world: &mut medium_kernel::World, space: &str, id: &str) {
    let nodes = world.space(space).unwrap();
    let p = medium_kernel::project(nodes, &world.library, 0.).unwrap();
    let writes = p.run_behaviour(&nodes[id]["action"], &world.library, None, None).unwrap();
    for (k, value) in writes {
        world.spaces.get_mut(space).unwrap()[k]["value"] = value;
    }
}

#[test]
fn follow_up_is_linked_to_one_deal_and_reversible() {
    let (_, mut world) = Store::memory(Some(SEED)).unwrap().read().unwrap();
    for (action, count, amount) in [
        ("row0go", "2 of 3", "$14,000"), ("row1go", "3 of 3", "$0"),
        ("row0go", "2 of 3", "$9,500"), ("reset", "1 of 3", "$23,500")
    ] {
        click(&mut world, "northstar", action);
        let p = medium_kernel::project(world.space("northstar").unwrap(), &world.library, 0.).unwrap();
        assert_eq!(p.resolved("covered_val").unwrap()["text"], count);
        assert_eq!(p.resolved("risk_val").unwrap()["text"], amount);
    }
}

#[test]
fn builder_stays_visible_and_each_choice_drafts_a_question() {
    let (_, mut world) = Store::memory(Some(SEED)).unwrap().read().unwrap();
    click(&mut world, "origin", "guided");
    for area in ["sales","cash","ops"] {
        click(&mut world, "origin", &format!("pick_{area}"));
        let nodes = world.space("origin").unwrap();
        let p = medium_kernel::project(nodes, &world.library, 0.).unwrap();
        assert!(!p.hidden(p.index["ask_box"]));
        for i in 0..2 {
            let id = format!("{area}{i}");
            assert!(!p.hidden(p.index[&id]));
            assert_eq!(nodes[&id]["role"], "ask");
            assert!(nodes[&id]["label"].as_str().unwrap().contains('?'));
        }
        click(&mut world, "origin", &format!("{area}_back"));
    }
}

#[test]
fn preview_upgrade_preserves_apps_and_skips_custom_homes() {
    let [mut original, preview]: [serde_json::Map<String, J>;2] =
        serde_json::from_str(include_str!("../src/home_v1.json")).unwrap();
    original.extend(preview);
    let mut seed: J = serde_json::from_str(SEED).unwrap();
    seed["spaces"].as_object_mut().unwrap().remove("northstar");
    let home = seed["spaces"]["origin"].as_object_mut().unwrap();
    let ids: Vec<_> = home.keys().skip_while(|k| *k != "guide_step").take_while(|k| *k != "hero_end").cloned().collect();
    for id in ids { home.remove(&id); }
    home.extend(original);
    home.insert("customer_card".into(),json!({"kind":"text","in":"apps","text":"My app"}));
    let mut db = Store::memory(Some(&seed.to_string())).unwrap();
    assert!(db.adopt_home(SEED).unwrap());
    assert!(!db.adopt_home(SEED).unwrap());
    let (_, w) = db.read().unwrap();
    assert_eq!(w.space("origin").unwrap()["customer_card"]["text"], "My app");
    assert!(w.space("northstar").is_ok());
    seed["spaces"]["origin"]["title"]["text"] = json!("My own title");
    assert!(!Store::memory(Some(&seed.to_string())).unwrap().adopt_home(SEED).unwrap());
}

#[test]
fn a_home_that_shares_parts_with_the_new_one_is_still_upgraded() {
    // a world made before the guided home: its own `ask_foot_out` is also in the new one, among the new parts
    let [original, _]: [serde_json::Map<String, J>; 2] = serde_json::from_str(include_str!("../src/home_v1.json")).unwrap();
    let mut seed: J = serde_json::from_str(SEED).unwrap();
    let shared = seed["spaces"]["origin"]["ask_foot_out"].clone();
    assert!(shared.is_object());
    seed["spaces"].as_object_mut().unwrap().remove("northstar");
    let home = seed["spaces"]["origin"].as_object_mut().unwrap();
    let ids: Vec<_> = home.keys().skip_while(|k| *k != "guide_step").take_while(|k| *k != "hero_end").cloned().collect();
    for id in ids { home.remove(&id); }
    home.extend(original);
    home.insert("ask_foot_out".into(), shared);
    let mut db = Store::memory(Some(&seed.to_string())).unwrap();
    assert!(db.adopt_home(SEED).unwrap());
    assert!(db.read().unwrap().1.space("origin").unwrap().contains_key("guide_step"));
}

#[test]
fn an_application_with_an_ai_worker_opens_from_its_file() {
    let mut db = Store::memory(Some(SEED)).unwrap();
    db.commit(&json!({"base": db.read().unwrap().0, "author": "t", "ops": [
        {"op": "space", "space": "desk"},
        {"op": "create", "space": "desk", "id": "draft", "node": {"kind": "state", "value": ""}},
        {"op": "create", "space": "desk", "id": "helper", "node": {"kind": "worker", "mode": "answer", "returns": "text", "into": "draft", "brief": "Say hello."}},
    ]})).unwrap();
    let doc = db.app_file("desk").unwrap();
    assert!(doc["nodes"].as_object().unwrap().contains_key("helper.status"));
    let space = db.import_app(&doc).unwrap().0;
    assert!(db.read().unwrap().1.space(&space).unwrap().contains_key("helper.status"));
}

#[test]
fn someone_with_a_seat_can_make_an_application_and_remove_it() {
    let mut db = Store::memory(Some(SEED)).unwrap();
    let me = db.add_member("Ana", Some("owner")).unwrap().id;
    db.act_as(Some(&me));
    db.keep_own_view(true);
    let mut ops = vec![json!({"op": "space", "space": "mine"}), json!({"op": "create", "space": "mine", "id": "title", "node": {"kind": "text", "text": "Mine"}})];
    ops.extend(medium_store::extra::home_card_ops("mine", "Mine", "example", "Made by someone with a seat."));
    let done = db.commit(&json!({"base": db.read().unwrap().0, "author": "human", "ops": ops})).unwrap();
    assert!(db.read().unwrap().1.space("mine").is_ok());
    db.commit(&json!({"base": done.revision, "author": "human", "ops": [{"op": "remove", "space": "mine"}, {"op": "delete", "space": "origin", "id": "mine_card", "tree": true}]})).unwrap();
    assert!(db.read().unwrap().1.space("mine").is_err());
}
