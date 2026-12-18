//! What real applications need from the engine: screens that come and go, regions that scroll,
//! list and text operators for records, and actions that choose.
use medium_kernel::{World, apply_batch, project};
use serde_json::{Value as J, json};

fn world(ops: J) -> World {
    let mut all = vec![json!({"op": "space", "space": "t"})];
    all.extend(ops.as_array().unwrap().iter().cloned());
    apply_batch(&World::empty(), &all).map(|(w, _)| w).unwrap_or_else(|e| panic!("{}: {}", e.code, e.message))
}

fn value(w: &World, id: &str) -> J {
    let p = project(w.space("t").unwrap(), &w.library, 0.0).unwrap();
    p.get(id, "value").unwrap().to_json()
}

#[test]
fn list_and_text_operators() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "rows", "node": {"kind": "state", "value": ["list", ["list", "a", 1], ["list", "b", 2], ["list", "c", 3]]}},
        {"op": "create", "space": "t", "id": "out", "node": {"kind": "state", "value": ["list",
            ["len", ["append", ["@", "rows", "value"], ["list", "d", 4]]],
            ["find", ["@", "rows", "value"], "r", ["eq", ["get", ["var", "r"], 0], "b"]],
            ["find", ["@", "rows", "value"], "r", ["eq", ["get", ["var", "r"], 0], "zz"]],
            ["get", ["get", ["remove", ["@", "rows", "value"], 0], 0], 0],
            ["get", ["get", ["insert", ["@", "rows", "value"], 0, ["list", "z", 0]], 0], 0],
            ["get", ["get", ["move", ["@", "rows", "value"], 0, 2], 2], 0],
            ["contains", "Hello World", "world"], ["contains", ["list", 1, 2], 2], ["starts", "Alpha", "al"],
            ["lower", "AbC"], ["upper", "abc"], ["trim", "  x "], ["split", "a,b", ","],
            ["number", "$1,250.5"], ["number", "n/a", -1], ["-", 10, 3, 2], ["le", "2026-01-05", "2026-01-20"],
            ["slice", "Hello", 0, 4], ["len", ["slice", ["@", "rows", "value"], -2]]]}}
    ]));
    assert_eq!(value(&w, "out"), json!([4, 1, -1, "b", "z", "a", true, true, true, "abc", "ABC", "x", ["a", "b"], 1250.5, -1, 5, true, "Hell", 2]));
}

#[test]
fn screens_take_no_room_while_hidden() {
    let ops = |screen: &str| json!([
        {"op": "create", "space": "t", "id": "screen", "node": {"kind": "state", "shape": ["one", "list", "about"], "value": screen}},
        {"op": "create", "space": "t", "id": "col", "node": {"kind": "group", "x": 0, "y": 0, "w": 300, "layout": "column", "gap": 10}},
        {"op": "create", "space": "t", "id": "list", "node": {"kind": "group", "in": "col", "layout": "column", "show": ["eq", ["@", "screen", "value"], "list"]}},
        {"op": "create", "space": "t", "id": "item", "node": {"kind": "text", "in": "list", "text": "Item"}},
        {"op": "create", "space": "t", "id": "about", "node": {"kind": "text", "in": "col", "text": "About", "show": ["eq", ["@", "screen", "value"], "about"]}}
    ]);
    let w = world(ops("list"));
    let p = project(w.space("t").unwrap(), &w.library, 0.0).unwrap();
    assert!(p.hidden(p.index["about"]));
    assert!(!p.hidden(p.index["item"]));
    let w = world(ops("about"));
    let p = project(w.space("t").unwrap(), &w.library, 0.0).unwrap();
    assert!(p.hidden(p.index["item"]), "a member of a hidden group is hidden too");
    assert_eq!(p.geom(p.index["about"]).1, 0.0, "the shown screen moves up into the room the hidden one left");
}

#[test]
fn scrolling_groups_keep_their_size_and_move_their_content() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "items", "node": {"kind": "state", "value": ["range", 0, 40]}},
        {"op": "create", "space": "t", "id": "box", "node": {"kind": "group", "x": 0, "y": 0, "w": 200, "h": 120, "layout": "column", "scroll": true}},
        {"op": "create", "space": "t", "id": "row", "node": {"kind": "group", "in": "box", "layout": "row", "each": ["@", "items", "value"]}},
        {"op": "create", "space": "t", "id": "label", "node": {"kind": "text", "in": "row", "text": ["cat", "Row ", ["item"]]}}
    ]));
    let mut p = project(w.space("t").unwrap(), &w.library, 0.0).unwrap();
    let b = p.index["box"];
    assert_eq!(p.geom(b).3, 120.0, "the window keeps its height");
    assert!(p.content_height(b) > 600.0, "its content is taller");
    let last = p.index["label.39"];
    assert_eq!(p.scroller(last), Some(b));
    let before = p.bounds(last).unwrap()[1];
    p.offsets.insert(b, 100.0);
    assert_eq!(p.bounds(last).unwrap()[1], before - 100.0, "scrolling moves the content up");
}

#[test]
fn actions_can_choose() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "draft", "node": {"kind": "state", "value": ""}},
        {"op": "create", "space": "t", "id": "tasks", "node": {"kind": "state", "value": ["list"]}},
        {"op": "create", "space": "t", "id": "add", "node": {"kind": "text", "text": "Add", "action": ["if", ["ne", ["trim", ["@", "draft", "value"]], ""],
            ["do", ["set", "tasks", ["append", ["@", "tasks", "value"], ["@", "draft", "value"]]], ["set", "draft", ""]]]}}
    ]));
    let click = |w: &World| apply_batch(w, &[json!({"op": "activate", "space": "t", "id": "add"})]).unwrap().0;
    let w = click(&w);
    assert_eq!(value(&w, "tasks"), json!([]), "an empty draft adds nothing");
    let w = apply_batch(&w, &[json!({"op": "patch", "space": "t", "id": "draft", "fields": {"value": "Ship it"}})]).unwrap().0;
    let w = click(&w);
    assert_eq!(value(&w, "tasks"), json!(["Ship it"]));
    assert_eq!(value(&w, "draft"), json!(""));
}

#[test]
fn workers_take_requests_and_come_with_members() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "prompt", "node": {"kind": "state", "value": "a todo app"}},
        {"op": "create", "space": "t", "id": "answer", "node": {"kind": "state", "value": ""}},
        {"op": "create", "space": "t", "id": "writer", "node": {"kind": "worker", "mode": "answer", "brief": "Answer in one line.", "into": "answer"}},
        {"op": "create", "space": "t", "id": "send", "node": {"kind": "text", "text": "Send", "action": ["run", "writer", ["cat", "Plan ", ["@", "prompt", "value"]]]}},
        {"op": "create", "space": "t", "id": "halt", "node": {"kind": "text", "text": "Stop", "action": ["stop", "writer"]}},
        {"op": "create", "space": "t", "id": "busy", "node": {"kind": "text", "text": ["if", ["eq", ["@", "writer.status", "value"], "running"], "Working", "Ready"]}}
    ]));
    assert_eq!(value(&w, "writer.status"), json!("idle"));
    assert_eq!(value(&w, "writer.steps"), json!([]));
    let act = |w: &World, id: &str| apply_batch(w, &[json!({"op": "activate", "space": "t", "id": id})]).unwrap().0;
    let w = act(&w, "send");
    assert_eq!(value(&w, "writer.request"), json!([1, "Plan a todo app"]));
    assert_eq!(value(&w, "writer.status"), json!("queued"));
    let w = act(&w, "send");
    assert_eq!(value(&w, "writer.request"), json!([2, "Plan a todo app"]), "every run is a new request");
    let w = act(&w, "halt");
    assert_eq!(value(&w, "writer.status"), json!("stopping"));
    // the runner writes members as ordinary patches; a status outside the list is refused by the contract
    let bad = apply_batch(&w, &[json!({"op": "patch", "space": "t", "id": "writer.status", "fields": {"value": "sleeping"}})]);
    assert!(bad.map(|(_, f)| !f.is_empty()).unwrap_or(true));
    // deleting the worker takes its members with it
    let w = apply_batch(&w, &[json!({"op": "delete", "space": "t", "id": "halt"}), json!({"op": "delete", "space": "t", "id": "send"}), json!({"op": "delete", "space": "t", "id": "busy"}), json!({"op": "delete", "space": "t", "id": "writer"})]).unwrap().0;
    assert!(w.space("t").unwrap().keys().all(|k| !k.starts_with("writer")));
    // a run must name a worker
    let r = apply_batch(&w, &[json!({"op": "create", "space": "t", "id": "x", "node": {"kind": "text", "text": "x", "action": ["run", "prompt"]}})]);
    assert!(r.is_err());
}

#[test]
fn steps_of_a_do_see_what_came_before() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "draft", "node": {"kind": "state", "value": "hello"}},
        {"op": "create", "space": "t", "id": "prompt", "node": {"kind": "state", "value": ""}},
        {"op": "create", "space": "t", "id": "log", "node": {"kind": "state", "value": ["list"]}},
        {"op": "create", "space": "t", "id": "ai", "node": {"kind": "worker", "mode": "answer"}},
        {"op": "create", "space": "t", "id": "go", "node": {"kind": "text", "text": "Go", "action": ["if", ["ne", ["@", "draft", "value"], ""], ["do",
            ["set", "prompt", ["cat", "Say: ", ["@", "draft", "value"]]],
            ["set", "draft", ""],
            ["if", ["eq", ["@", "draft", "value"], ""], ["set", "log", ["append", ["@", "log", "value"], "cleared"]]],
            ["run", "ai", ["@", "prompt", "value"]]]]}}
    ]));
    let w = apply_batch(&w, &[json!({"op": "activate", "space": "t", "id": "go"})]).unwrap().0;
    assert_eq!(value(&w, "ai.request"), json!([1, "Say: hello"]), "the run reads the prompt set just before it");
    assert_eq!(value(&w, "log"), json!(["cleared"]), "a later if sees the cleared draft");
}

#[test]
fn actions_read_as_plain_words() {
    use medium_kernel::describe_action;
    let a = json!(["if", ["ne", ["@", "draft", "value"], ""], ["do", ["set", "msgs", ["append", ["@", "msgs", "value"], ["@", "draft", "value"]]], ["run", "ai", ["@", "draft", "value"]], ["set", "draft", ""]]]);
    assert_eq!(describe_action(&a), "when a condition holds, adds an item to msgs, then runs the AI worker ai, then sets draft to \"\"");
    assert_eq!(describe_action(&json!(["set", "screen", "detail"])), "sets screen to \"detail\"");
    assert_eq!(describe_action(&json!(["set", "open", ["not", ["@", "open", "value"]]])), "switches open on or off");
}

fn ambient_project(w: &World, amb: &medium_kernel::Ambient) -> medium_kernel::Projection {
    medium_kernel::project_in(w.space("t").unwrap(), &w.library, 0.0, &medium_kernel::layout::Estimate, amb).unwrap()
}

#[test]
fn a_space_can_fill_the_window() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "app", "node": {"kind": "group", "layout": "row", "w": ["window", "w"], "h": ["window", "h"]}},
        {"op": "create", "space": "t", "id": "side", "node": {"kind": "group", "in": "app", "layout": "column", "w": 240}},
        {"op": "create", "space": "t", "id": "main", "node": {"kind": "group", "in": "app", "layout": "column", "grow": 1}},
        {"op": "create", "space": "t", "id": "t1", "node": {"kind": "text", "in": "main", "text": "hello"}},
    ]));
    for (ww, wh) in [(900.0, 540.0), (1280.0, 800.0), (1600.0, 1000.0)] {
        let p = ambient_project(&w, &medium_kernel::Ambient { window: [ww, wh], ..Default::default() });
        assert!(p.uses_window);
        let main = p.bounds(p.index["main"]).unwrap();
        assert_eq!((main[0], main[2], main[3]), (240.0, ww, wh), "at {ww}x{wh}");
    }
    // without a window, the standard frame
    assert_eq!(project(w.space("t").unwrap(), &w.library, 0.0).unwrap().bounds(1).map(|b| b[3]), Some(540.0));
}

#[test]
fn hover_press_and_focus_reach_the_whole_control() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "n", "node": {"kind": "state", "value": 0}},
        {"op": "create", "space": "t", "id": "btn", "node": {"kind": "group", "layout": "row", "pad": 8, "fill": ["if", ["hover"], "#333333", "#111111"], "action": ["set", "n", 1]}},
        {"op": "create", "space": "t", "id": "label", "node": {"kind": "text", "in": "btn", "text": "Go", "color": ["if", ["hover"], "#ffffff", "#999999"]}},
        {"op": "create", "space": "t", "id": "ico", "node": {"kind": "icon", "in": "btn", "name": "send", "color": ["if", ["pressed"], "#ff0000", "#999999"]}},
        {"op": "create", "space": "t", "id": "other", "node": {"kind": "text", "x": 0, "y": 100, "text": "x", "color": ["if", ["hover"], "#ffffff", "#999999"]}},
    ]));
    let fill = |p: &medium_kernel::Projection, id: &str, f: &str| p.get(id, f).unwrap().text();
    let idle = ambient_project(&w, &Default::default());
    assert_eq!(fill(&idle, "btn", "fill"), "#111111");
    assert!(idle.uses_pointer);
    // pointing at the label lights the button and the label; the unrelated text stays as it was
    let over = ambient_project(&w, &medium_kernel::Ambient { hover: Some("label".into()), ..Default::default() });
    assert_eq!((fill(&over, "btn", "fill"), fill(&over, "label", "color"), fill(&over, "other", "color")), ("#333333".into(), "#ffffff".into(), "#999999".into()));
    // pointing at the button's padding lights its label too
    let pad = ambient_project(&w, &medium_kernel::Ambient { hover: Some("btn".into()), pressed: Some("btn".into()), ..Default::default() });
    assert_eq!((fill(&pad, "label", "color"), fill(&pad, "ico", "color")), ("#ffffff".into(), "#ff0000".into()));
    // the icon is a 20 by 20 square in the row
    let b = idle.bounds(idle.index["ico"]).unwrap();
    assert_eq!((b[2] - b[0], b[3] - b[1]), (20.0, 20.0));
}

#[test]
fn popovers_float_beside_their_anchor() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "open", "node": {"kind": "state", "value": true}},
        {"op": "create", "space": "t", "id": "bar", "node": {"kind": "group", "layout": "row", "x": 100, "y": 50, "gap": 10}},
        {"op": "create", "space": "t", "id": "a", "node": {"kind": "text", "in": "bar", "text": "File"}},
        {"op": "create", "space": "t", "id": "b", "node": {"kind": "text", "in": "bar", "text": "Edit", "action": ["set", "open", ["not", ["@", "open", "value"]]]}},
        {"op": "create", "space": "t", "id": "menu", "node": {"kind": "group", "in": "bar", "over": "b", "show": ["@", "open", "value"], "layout": "column", "pad": 6, "w": 120}},
        {"op": "create", "space": "t", "id": "m1", "node": {"kind": "text", "in": "menu", "text": "Undo"}},
        {"op": "create", "space": "t", "id": "edge", "node": {"kind": "group", "layout": "column", "x": 850, "y": 500, "w": 40}},
        {"op": "create", "space": "t", "id": "tip", "node": {"kind": "group", "in": "edge", "over": "edge", "layout": "column", "w": 200, "h": 60}},
    ]));
    let p = ambient_project(&w, &Default::default());
    let (anchor, menu, item) = (p.bounds(p.index["b"]).unwrap(), p.bounds(p.index["menu"]).unwrap(), p.bounds(p.index["m1"]).unwrap());
    assert_eq!((menu[0], menu[1]), (anchor[0], anchor[3] + 6.0), "below its anchor");
    assert!(item[0] >= menu[0] && item[1] >= menu[1], "its members move with it");
    // it takes no room in the row it is declared in
    let bar = p.bounds(p.index["bar"]).unwrap();
    assert!(bar[2] < menu[0] + 120.0);
    // kept inside the window
    let tip = p.bounds(p.index["tip"]).unwrap();
    assert!(tip[2] <= 900.0 && tip[3] <= 540.0, "{tip:?}");
    // a popover must name a part that exists
    let bad = apply_batch(&w, &[json!({"op": "patch", "space": "t", "id": "menu", "fields": {"over": "nothing"}})]);
    assert!(bad.is_err());
}

#[test]
fn a_group_that_scrolls_from_its_end_opens_at_its_newest_content() {
    let rows = json!(["list", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
    let build = |scroll: J| world(json!([
        {"op": "create", "space": "t", "id": "rows", "node": {"kind": "state", "value": rows}},
        {"op": "create", "space": "t", "id": "log", "node": {"kind": "group", "layout": "column", "x": 0, "y": 100, "w": 200, "h": 90, "scroll": scroll}},
        {"op": "create", "space": "t", "id": "row", "node": {"kind": "group", "in": "log", "layout": "row", "h": 30, "each": ["@", "rows", "value"]}},
        {"op": "create", "space": "t", "id": "label", "node": {"kind": "text", "in": "row", "text": ["item"], "size": 12}},
    ]));
    let at = |w: &World, id: &str| { let p = ambient_project(w, &Default::default()); p.bounds(p.index[id]).unwrap() };
    // from the start: the first row is at the top of the box and the last is far below it
    let top = build(json!(true));
    assert_eq!(at(&top, "row.0")[1], 100.0);
    assert!(at(&top, "row.9")[3] > 190.0);
    // from the end: the last row ends at the bottom of the box and the first is above it
    let end = build(json!("end"));
    assert_eq!(at(&end, "row.9")[3], 190.0);
    assert!(at(&end, "row.0")[1] < 100.0);
    // content shorter than the box stays at the top either way
    let short = world(json!([
        {"op": "create", "space": "t", "id": "log", "node": {"kind": "group", "layout": "column", "x": 0, "y": 100, "w": 200, "h": 90, "scroll": "end"}},
        {"op": "create", "space": "t", "id": "one", "node": {"kind": "text", "in": "log", "text": "only", "size": 12}},
    ]));
    assert_eq!(at(&short, "one")[1], 100.0);
}

#[test]
fn keys_and_icons_are_checked() {
    use medium_kernel::keys_match;
    assert!(keys_match("cmd+k", "k", true, false, false));
    assert!(!keys_match("cmd+k", "k", false, false, false));
    assert!(keys_match("shift+enter", "enter", false, true, false));
    assert!(keys_match("?", "?", false, true, false), "a printable key that needs shift");
    assert!(keys_match("esc", "escape", false, false, false));
    let w = world(json!([{"op": "create", "space": "t", "id": "s", "node": {"kind": "state", "value": 0}}]));
    for (node, ok) in [
        (json!({"kind": "text", "text": "x", "keys": "cmd+k", "action": ["set", "s", 1]}), true),
        (json!({"kind": "text", "text": "x", "keys": "hyper+k"}), false),
        (json!({"kind": "icon", "name": "send"}), true),
        (json!({"kind": "icon", "name": "no-such-icon"}), false),
        (json!({"kind": "icon"}), false),
    ] {
        let r = apply_batch(&w, &[json!({"op": "create", "space": "t", "id": "e", "node": node})]);
        assert_eq!(r.is_ok(), ok, "{node}: {:?}", r.err().map(|e| e.message));
    }
}

#[test]
fn images_need_a_box_and_a_known_fit() {
    let try_ops = |node: J| apply_batch(&World::empty(), &[json!({"op": "space", "space": "t"}), json!({"op": "create", "space": "t", "id": "pic", "node": node})]).map(|_| ()).map_err(|e| e.message);
    assert!(try_ops(json!({"kind": "image", "src": "owl", "w": 40})).unwrap_err().contains("needs `w` and `h`"));
    assert!(try_ops(json!({"kind": "image", "src": "owl", "w": 40, "h": 40, "fit": "zoom"})).unwrap_err().contains("cover"));
    assert!(try_ops(json!({"kind": "image", "src": "owl", "w": 40, "h": 40, "fit": "contain", "radius": 20})).is_ok());
    // src is an expression, so each row of a list can show its own picture
    let w = world(json!([
        {"op": "create", "space": "t", "id": "people", "node": {"kind": "state", "value": ["list", ["list", "Ana", "ana"], ["list", "Bo", "bo"]]}},
        {"op": "create", "space": "t", "id": "row", "node": {"kind": "group", "x": 0, "y": 0, "layout": "row", "gap": 8}},
        {"op": "create", "space": "t", "id": "face", "node": {"kind": "image", "in": "row", "each": ["@", "people", "value"], "src": ["get", ["item"], 1], "w": 32, "h": 32}}
    ]));
    let p = project(w.space("t").unwrap(), &w.library, 0.0).unwrap();
    assert_eq!(p.get("face.1", "src").unwrap().to_json(), json!("bo"));
}

#[test]
fn a_space_is_removed_whole_and_the_observatory_never_is() {
    let w = world(json!([{"op": "create", "space": "t", "id": "a", "node": {"kind": "state", "value": 1}}]));
    let (after, _) = apply_batch(&w, &[json!({"op": "remove", "space": "t"})]).unwrap();
    assert!(after.space("t").is_err());
    assert!(apply_batch(&w, &[json!({"op": "remove", "space": "nowhere"})]).is_err());
    let home = apply_batch(&World::empty(), &[json!({"op": "space", "space": "origin"})]).map(|(w, _)| w);
    if let Ok(home) = home {
        assert!(apply_batch(&home, &[json!({"op": "remove", "space": "origin"})]).is_err());
    }
}

#[test]
fn an_input_box_reads_focus_throughout_and_a_newer_part_replaces_an_older_one() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "v", "node": {"kind": "state", "value": ""}},
        {"op": "create", "space": "t", "id": "box", "node": {"kind": "group", "layout": "row", "pad": 8, "color": ["if", ["focus"], "#ff0000", "#111111"]}},
        {"op": "create", "space": "t", "id": "txt", "node": {"kind": "text", "in": "box", "text": ["@", "v", "value"], "edit": "v"}},
        {"op": "create", "space": "t", "id": "hint", "node": {"kind": "text", "in": "box", "text": "Name", "color": ["if", ["focus"], "#00ff00", "#999999"]}},
    ]));
    let typing = ambient_project(&w, &medium_kernel::Ambient { focus: Some("txt".into()), ..Default::default() });
    let read = |id: &str| typing.get(id, "color").unwrap().text();
    assert_eq!((read("box"), read("hint")), ("#ff0000".to_string(), "#00ff00".to_string()));
    // adopt: a later version of a capability replaces the one here; the same version leaves it alone
    let part = |v: u64, d: &str| json!({"p": {"type": "function", "version": v, "description": d, "params": [], "body": "#111111", "tests": []}});
    let (one, _) = apply_batch(&w, &[json!({"op": "adopt", "library": part(1, "first")})]).unwrap();
    let (same, _) = apply_batch(&one, &[json!({"op": "adopt", "library": part(1, "again")})]).unwrap();
    let (two, _) = apply_batch(&one, &[json!({"op": "adopt", "library": part(2, "second")})]).unwrap();
    assert_eq!((same.library["p"]["description"].as_str(), two.library["p"]["description"].as_str()), (Some("first"), Some("second")));
}

#[test]
fn unique_gives_the_distinct_values_to_group_by() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "rows", "node": {"kind": "state", "value": ["list", ["list", "a", "Won"], ["list", "b", "Open"], ["list", "c", "Won"]]}},
        {"op": "create", "space": "t", "id": "stages", "node": {"kind": "state", "value": ["unique", ["map", ["@", "rows", "value"], "r", ["get", ["var", "r"], 1]]]}},
    ]));
    assert_eq!(value(&w, "stages"), json!(["Won", "Open"]));
}

#[test]
fn removing_a_space_is_never_how_one_entity_is_taken_out() {
    let w = world(json!([{"op": "create", "space": "t", "id": "a", "node": {"kind": "state", "value": 1}}]));
    let err = apply_batch(&w, &[json!({"op": "remove", "space": "t", "id": "a"})]).err().unwrap();
    assert_eq!(err.code, "malformed_operation");
    assert!(apply_batch(&w, &[json!({"op": "remove", "space": "t"})]).is_ok());
}

#[test]
fn a_column_too_tall_for_its_room_takes_the_height_from_what_scrolls() {
    // a side column with a fixed panel and a panel whose body scrolls, in a row shorter than both
    let w = world(json!([
        {"op": "create", "space": "t", "id": "main", "node": {"kind": "group", "layout": "row", "x": 0, "y": 0, "w": 400, "h": 200}},
        {"op": "create", "space": "t", "id": "side", "node": {"kind": "group", "in": "main", "layout": "column", "gap": 10, "grow": 1}},
        {"op": "create", "space": "t", "id": "fixed", "node": {"kind": "group", "in": "side", "layout": "column", "h": 90}},
        {"op": "create", "space": "t", "id": "panel", "node": {"kind": "group", "in": "side", "layout": "column", "pad": 10, "grow": 1}},
        {"op": "create", "space": "t", "id": "body", "node": {"kind": "group", "in": "panel", "layout": "column", "grow": 1, "scroll": true}},
        {"op": "create", "space": "t", "id": "line", "node": {"kind": "group", "in": "body", "layout": "row", "h": 30, "each": ["list", 1, 2, 3, 4, 5, 6, 7, 8]}}
    ]));
    let p = project(w.space("t").unwrap(), &w.library, 0.0).unwrap();
    let b = |id: &str| p.bounds(p.index[id]).unwrap();
    // the side column is the row's height, the scrolling panel ends where it ends, the fixed one is whole
    assert!((b("side")[3] - 200.0).abs() < 0.6, "{:?}", b("side"));
    assert!((b("panel")[3] - 200.0).abs() < 0.6, "{:?}", b("panel"));
    assert!((b("fixed")[3] - b("fixed")[1] - 90.0).abs() < 0.6);
    assert!(b("body")[3] <= 190.6, "{:?}", b("body"));
}

#[test]
fn a_word_too_long_for_its_cell_stays_inside_it() {
    // two cells sharing a row by `grow`, the first holding one long word; a second row limits it to one line
    let long = "maria.fernanda.albuquerque@acme-industries.example.com";
    let w = world(json!([
        {"op": "create", "space": "t", "id": "row", "node": {"kind": "group", "layout": "row", "gap": 10, "x": 0, "y": 0, "w": 210}},
        {"op": "create", "space": "t", "id": "a", "node": {"kind": "group", "in": "row", "layout": "row", "grow": 1}},
        {"op": "create", "space": "t", "id": "mail", "node": {"kind": "text", "in": "a", "text": long, "size": 12}},
        {"op": "create", "space": "t", "id": "b", "node": {"kind": "group", "in": "row", "layout": "row", "grow": 1}},
        {"op": "create", "space": "t", "id": "next", "node": {"kind": "text", "in": "b", "text": "Open", "size": 12}},
        {"op": "create", "space": "t", "id": "row2", "node": {"kind": "group", "layout": "row", "gap": 10, "x": 0, "y": 200, "w": 210}},
        {"op": "create", "space": "t", "id": "c", "node": {"kind": "group", "in": "row2", "layout": "row", "grow": 1}},
        {"op": "create", "space": "t", "id": "short", "node": {"kind": "text", "in": "c", "text": long, "size": 12, "lines": 1}},
        {"op": "create", "space": "t", "id": "d", "node": {"kind": "group", "in": "row2", "layout": "row", "grow": 1}}
    ]));
    let p = project(w.space("t").unwrap(), &w.library, 0.0).unwrap();
    let b = |id: &str| p.bounds(p.index[id]).unwrap();
    // the word is broken over several lines inside its cell and ends before the next cell begins
    assert!(b("mail")[2] <= b("a")[2] + 0.6 && b("mail")[2] <= b("next")[0], "{:?} {:?}", b("mail"), b("next"));
    assert!(b("mail")[3] - b("mail")[1] > 12.0 * 1.25 * 2.0, "{:?}", b("mail"));
    // with `lines` it keeps to that many, and is no wider than its cell either
    assert!((b("short")[3] - b("short")[1] - 15.0).abs() < 0.6 && b("short")[2] <= b("c")[2] + 0.6, "{:?}", b("short"));
}

#[test]
fn a_member_of_a_part_reads_as_its_field() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "form", "node": {"kind": "group", "x": 0, "y": 0}},
        {"op": "create", "space": "t", "id": "form.value", "node": {"kind": "state", "in": "form", "value": "Ana"}},
        {"op": "create", "space": "t", "id": "out", "node": {"kind": "state", "value": ["cat", "Hello ", ["@", "form", "value"]]}}
    ]));
    assert_eq!(value(&w, "out"), json!("Hello Ana"));
}

#[test]
fn company_records_are_one_value_in_every_application() {
    use medium_kernel::{World, apply_batch};
    use serde_json::json;
    let shape = json!(["list", ["row", ["id", "text"], ["name", "text"]]]);
    let w = World::empty();
    let (w, _) = apply_batch(&w, &[
        json!({"op": "space", "space": "crm"}),
        json!({"op": "create", "space": "crm", "id": "clients", "node": {"kind": "state", "shared": "customers", "shape": shape, "value": ["list", ["list", "c1", "Acme"]]}}),
    ]).unwrap();
    // a newcomer with the same name and shape starts with what the company has, not with its own sample
    let (w, _) = apply_batch(&w, &[
        json!({"op": "space", "space": "billing"}),
        json!({"op": "create", "space": "billing", "id": "customers", "node": {"kind": "state", "shared": "customers", "shape": shape, "value": ["list"]}}),
        json!({"op": "create", "space": "billing", "id": "other", "node": {"kind": "state", "shared": "customers", "shape": ["list", "text"], "value": ["list", "x"]}}),
    ]).unwrap();
    assert_eq!(w.spaces["billing"]["customers"]["value"], json!(["list", ["list", "c1", "Acme"]]));
    // a change in one application reaches the other; a namesake with another shape is left alone
    let (w, _) = apply_batch(&w, &[json!({"op": "patch", "space": "billing", "id": "customers", "fields": {"value": ["list", ["list", "c1", "Acme"], ["list", "c2", "Globex"]]}})]).unwrap();
    assert_eq!(w.spaces["crm"]["clients"]["value"], w.spaces["billing"]["customers"]["value"]);
    assert_eq!(w.spaces["crm"]["clients"]["value"].as_array().unwrap().len(), 3);
    assert_eq!(w.spaces["billing"]["other"]["value"], json!(["list", "x"]));
}

#[test]
fn forms_with_one_meaning_are_taken_as_meant() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "rows", "node": {"kind": "state", "value": ["list", ["list", "a", 1], ["list", "b", 2]]}},
        // the sum of a field of each row, written like map
        {"op": "create", "space": "t", "id": "total", "node": {"kind": "state", "value": ["sum", ["@", "rows", "value"], "r", ["get", ["var", "r"], 1]]}},
        // plain values whose first is no operator's name are a list
        {"op": "create", "space": "t", "id": "tabs", "node": {"kind": "state", "value": ["Projects", "Tasks"]}}
    ]));
    assert_eq!(value(&w, "total"), json!(3));
    assert_eq!(value(&w, "tabs"), json!(["Projects", "Tasks"]));
    // a first value that could be a misspelt operator is still refused, and told how a list is written
    let e = apply_batch(&World::empty(), &[json!({"op": "space", "space": "t"}), json!({"op": "create", "space": "t", "id": "x", "node": {"kind": "state", "value": ["uper", "abc"]}})]).err().expect("refused");
    assert!(e.message.contains("[\"list\", ...]"), "{}", e.message);
}

#[test]
fn records_are_read_and_changed_by_field_name() {
    let w = world(json!([
        {"op": "create", "space": "t", "id": "tasks", "node": {"kind": "state", "shape": ["list", ["row", ["id", "text"], ["title", "text"], ["hours", "number"], ["done", "bool"]]], "value": ["list", ["list", "t1", "Draw", 3, false], ["list", "t2", "Ship", 5, true]]}},
        {"op": "create", "space": "t", "id": "ui", "node": {"kind": "state", "shape": ["row", ["client", "text"], ["mode", "text"]], "value": ["list", "c1", "board"]}},
        {"op": "create", "space": "t", "id": "hours", "node": {"kind": "state", "value": ["sum", ["@", "tasks", "value"], "r", ["get", ["var", "r"], "tasks.hours"]]}},
        {"op": "create", "space": "t", "id": "ticked", "node": {"kind": "state", "value": ["get", ["with", ["get", ["@", "tasks", "value"], 0], "tasks.done", true], "tasks.done"]}},
        {"op": "create", "space": "t", "id": "mode", "node": {"kind": "state", "value": ["@", "ui", "mode"]}}
    ]));
    assert_eq!(value(&w, "hours"), json!(8));
    assert_eq!(value(&w, "ticked"), json!(true));
    assert_eq!(value(&w, "mode"), json!("board"));
    let bad = apply_batch(&w, &[json!({"op": "create", "space": "t", "id": "x", "node": {"kind": "state", "value": ["get", ["get", ["@", "tasks", "value"], 0], "tasks.owner"]}})]).err().expect("refused");
    assert!(bad.message.contains("they have: id, title, hours, done"), "{}", bad.message);
}
