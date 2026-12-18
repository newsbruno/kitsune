//! Slips in a builder's program that have one sensible reading, put right here in microseconds. Each of these
//! was seen to cost a build a refusal, a minute and another call to a model (the clinic trial, 16 December 2026).
use serde_json::{Map, Value as J, json};

/// The fields of an operation that say what is shown, and not what happens on a press.
fn fields(op: &mut J) -> impl Iterator<Item = (&String, &mut J)> {
    let key = match op["op"].as_str() { Some("create") => "node", Some("patch") => "fields", Some("use") => "args", _ => "" };
    op.get_mut(key).and_then(J::as_object_mut).into_iter().flat_map(|m| m.iter_mut()).filter(|(k, _)| !matches!(k.as_str(), "action" | "edit" | "drag" | "tick" | "kind" | "in"))
}

/// Six or eight hexadecimal digits are a colour whose "#" was forgotten.
pub fn hexed(s: &str) -> Option<String> {
    (matches!(s.len(), 6 | 8) && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{s}"))
}

/// The words an expression may give: itself when it is plain text, or the branches of an `if`.
fn given(j: &mut J, with: &mut dyn FnMut(&str) -> Option<String>) {
    match j {
        J::String(s) => {
            if let Some(t) = with(s) {
                *s = t;
            }
        }
        J::Array(a) if a.first() == Some(&json!("if")) => a.iter_mut().skip(2).for_each(|b| given(b, with)),
        _ => {}
    }
}

/// Puts right what needs no judgement: an icon the set does not have becomes the nearest one it does, also
/// where an `if` chooses between two; a colour gets its "#"; `["sort", list]` sorts by the items themselves.
pub fn tidy(ops: &mut [J]) {
    for op in ops.iter_mut() {
        let icon = op["node"]["kind"] == "icon" || (op["op"] == "patch" && op["fields"].get("name").is_some());
        for (k, v) in fields(op) {
            sorts(v);
            match k.as_str() {
                "name" if icon => given(v, &mut |s| (medium_kernel::icons::get(s).is_none()).then(|| near(s))),
                "color" | "fill" => given(v, &mut hexed),
                _ => {}
            }
        }
    }
}

/// The icon nearest to a name the set does not have: one that shares a word with it, else a plain circle.
pub fn near(name: &str) -> String {
    let close = medium_kernel::icons::suggest(name);
    if name.split(['-', '_']).any(|w| w.len() > 2 && close.contains(w)) { close.split(", ").next().unwrap_or("circle").to_string() } else { "circle".to_string() }
}

fn sorts(j: &mut J) {
    if let J::Array(a) = j {
        a.iter_mut().for_each(sorts);
        if a.len() == 2 && a[0] == "sort" {
            a.extend([json!("it"), json!(["var", "it"])]);
        }
    }
}

/// Whether a refusal says that a program reads a record that is not there.
pub fn missing_record(problems: &[String]) -> bool {
    problems.iter().any(|p| p.contains("\"get\" needs a list") || p.contains("is outside a list of"))
}

/// The same program, showing a blank where the record it looks for does not exist: a patient with no next
/// visit, a list with nothing chosen. Only what is shown changes; a press still refuses to store a record
/// that was not found. Where a list is expected the blank is an empty list, and for an amount it is zero.
pub fn blanks(ops: &[J]) -> Vec<J> {
    const OF_LISTS: &[&str] = &["map", "filter", "sort", "find", "reduce", "len", "unique", "reverse", "sum", "join", "slice", "concat", "append", "put", "remove", "insert"];
    const OF_AMOUNTS: &[&str] = &["+", "-", "*", "/", "min", "max", "abs", "round", "floor", "ceil", "money", "fmt", "percent", "lt", "gt", "le", "ge", "range"];
    fn blank(j: &mut J, empty: &J) {
        let J::Array(a) = j else { return };
        let Some(op) = a.first().and_then(J::as_str).map(str::to_string) else { return };
        for (i, x) in a.iter_mut().enumerate().skip(1) {
            let inner = match op.as_str() {
                // a record looked for inside a record that was not found: nothing to look in
                "get" if i == 1 => json!(["list"]),
                o if i == 1 && OF_LISTS.contains(&o) => json!(["list"]),
                o if OF_AMOUNTS.contains(&o) => json!(0),
                "if" if i > 1 => empty.clone(),
                _ => json!(""),
            };
            blank(x, &inner);
        }
        if op == "get" && a.len() == 3 {
            a.push(empty.clone());
        }
    }
    let mut out = ops.to_vec();
    for op in out.iter_mut() {
        for (k, v) in fields(op) {
            let empty = match k.as_str() {
                "each" | "options" | "rows" | "items" => json!(["list"]),
                "x" | "y" | "w" | "h" | "size" | "opacity" | "x2" | "y2" => json!(0),
                "fill" | "color" => json!("#00000000"),
                _ => json!(""),
            };
            blank(v, &empty);
        }
    }
    out
}

/// The parts a person chooses with, and the member of each that takes the press.
const CHOOSERS: &[(&str, &str)] = &[("select", "item"), ("segmented", "opt"), ("toggle", "tap")];

/// An action given to a menu, a row of choices or a switch is what should happen when the choice changes.
/// Put on the part's frame it would run only on a press beside the choices, so it is moved to where the choice
/// is made, after the part's own step: the action then reads the new choice.
pub fn changes(ops: &mut Vec<J>, library: &Map<String, J>) {
    fn named(j: &mut J, part: &str, own: &Map<String, J>) {
        if let J::Array(a) = j {
            a.iter_mut().for_each(|x| named(x, part, own));
            if matches!(a.first().and_then(J::as_str), Some("@" | "set")) {
                if let Some(n) = a.get(1).and_then(J::as_str).filter(|n| own.contains_key(*n)) {
                    a[1] = json!(format!("{part}.{n}"));
                }
            }
        }
    }
    let mut out: Vec<J> = Vec::with_capacity(ops.len());
    let mut done: Vec<J> = vec![];
    for mut op in std::mem::take(ops) {
        // a repaired menu brings its action again: the change made for the one before it goes
        if op["op"] == "patch" && done.contains(&op["id"]) {
            continue;
        }
        let member = CHOOSERS.iter().find(|c| op["op"] == "use" && op["name"] == c.0).map(|c| c.1);
        let own = op["name"].as_str().and_then(|n| library.get(n)).and_then(|p| p["nodes"].as_object());
        let moved = match (member, own, op["id"].as_str().map(str::to_string)) {
            (Some(m), Some(own), Some(id)) if op["fields"]["action"].is_array() && own.get(m).is_some_and(|n| n["action"].is_array()) => {
                let mut step = own[m]["action"].clone();
                named(&mut step, &id, own);
                let then = op["fields"].as_object_mut().and_then(|f| f.shift_remove("action")).unwrap_or(J::Null);
                Some(json!({"op": "patch", "space": op["space"], "id": format!("{id}.{m}"), "fields": {"action": ["do", step, then]}}))
            }
            _ => None,
        };
        out.push(op);
        done.extend(moved.iter().map(|m| m["id"].clone()));
        out.extend(moved);
    }
    *ops = out;
}

/// A state and a text box given the same id are one thing: the box brings a state of its own. The bare state goes,
/// its text becomes the box's, and what set or typed into it now means the box's value.
pub fn single(ops: &mut Vec<J>) {
    let boxes: Vec<String> = ops.iter().filter(|o| o["op"] == "use" && matches!(o["name"].as_str(), Some("field" | "slider"))).filter_map(|o| o["id"].as_str().map(str::to_string)).collect();
    for id in boxes {
        let Some(at) = ops.iter().position(|o| o["op"] == "create" && o["id"] == id.as_str() && o["node"]["kind"] == "state") else { continue };
        let was = ops.remove(at)["node"]["value"].clone();
        fn renamed(j: &mut J, id: &str) {
            match j {
                J::Array(a) => {
                    a.iter_mut().for_each(|x| renamed(x, id));
                    if matches!(a.first().and_then(J::as_str), Some("@" | "set")) && a.get(1) == Some(&json!(id)) {
                        a[1] = json!(format!("{id}.value"));
                    }
                }
                J::Object(m) => m.iter_mut().for_each(|(k, v)| if k == "edit" && v == id { *v = json!(format!("{id}.value")) } else { renamed(v, id) }),
                _ => {}
            }
        }
        for op in ops.iter_mut() {
            renamed(op, &id);
            let reads_itself = op["args"]["value"] == json!(["@", format!("{id}.value"), "value"]);
            if op["id"] == id.as_str() && op["op"] == "use" && (op["args"].get("value").is_none() || op["args"]["value"] == "" || reads_itself) {
                if !op["args"].is_object() {
                    op["args"] = json!({});
                }
                op["args"]["value"] = was.clone();
            }
        }
    }
}

/// A new record's id, worked out from the list it joins (its length, say), is another one as soon as the record is
/// in: what the same action stores after that (the open record, a line in a history) would point at nothing. So
/// it is worked out once, kept, and used by every step. `nodes`: what is in the space already.
pub fn steady(ops: &mut Vec<J>, nodes: &Map<String, J>) {
    let mut formulas: std::collections::HashMap<String, J> = nodes.iter().filter(|(_, n)| n["kind"] == "state").map(|(k, n)| (k.clone(), n["value"].clone())).collect();
    formulas.extend(ops.iter().filter(|o| o["node"]["kind"] == "state").filter_map(|o| Some((o["id"].as_str()?.to_string(), o["node"]["value"].clone()))));
    fn reads(j: &J, list: &str, of: &std::collections::HashMap<String, J>, deep: usize) -> bool {
        let Some(a) = j.as_array() else { return false };
        if a.first() == Some(&json!("@")) {
            let Some(n) = a.get(1).and_then(J::as_str) else { return false };
            return n == list || (deep < 12 && of.get(n).is_some_and(|v| reads(v, list, of, deep + 1)));
        }
        a.iter().skip(1).any(|x| reads(x, list, of, deep))
    }
    fn holds(j: &J, e: &J) -> bool {
        j == e || j.as_array().is_some_and(|a| a.iter().any(|x| holds(x, e)))
    }
    fn swap(j: &mut J, e: &J, by: &J) {
        if j == e {
            *j = by.clone();
        } else if let J::Array(a) = j {
            a.iter_mut().for_each(|x| swap(x, e, by));
        }
    }
    /// The records an action adds: the list each joins, and its fields.
    fn added(j: &J, out: &mut Vec<(String, Vec<J>)>) {
        let Some(a) = j.as_array() else { return };
        if a.first() == Some(&json!("set")) && a.len() == 3 && a[2][0] == "append" && a[2][2][0] == "list" {
            if let (Some(l), Some(f)) = (a[1].as_str(), a[2][2].as_array()) {
                out.push((l.to_string(), f[1..].to_vec()));
            }
        }
        a.iter().for_each(|x| added(x, out));
    }
    fn walk(j: &mut J, name: &str, of: &std::collections::HashMap<String, J>, made: &mut Vec<String>) {
        let J::Array(a) = j else { return };
        a.iter_mut().for_each(|x| walk(x, name, of, made));
        if a.first() != Some(&json!("do")) {
            return;
        }
        let mut first = vec![];
        for i in 1..a.len() {
            let mut records = vec![];
            added(&a[i], &mut records);
            for (list, fields) in records {
                for e in fields.iter().filter(|e| reads(e, &list, of, 0)) {
                    if a[i + 1..].iter().any(|later| holds(later, e)) {
                        let id = if made.is_empty() { name.to_string() } else { format!("{name}{}", made.len() + 1) };
                        let kept = json!(["@", id, "value"]);
                        a[i..].iter_mut().for_each(|s| swap(s, e, &kept));
                        first.push(json!(["set", id, e]));
                        made.push(id);
                    }
                }
            }
        }
        a.splice(1..1, first);
    }
    let there: std::collections::HashSet<String> = nodes.keys().cloned().chain(ops.iter().filter_map(|o| o["id"].as_str().map(str::to_string))).collect();
    let mut out = Vec::with_capacity(ops.len());
    for mut op in std::mem::take(ops) {
        let mut made = vec![];
        if let Some(id) = op["id"].as_str().map(|i| i.replace('.', "_")) {
            for place in ["node", "fields"] {
                if let Some(a) = op.get_mut(place).and_then(|n| n.get_mut("action")) {
                    walk(a, &format!("{id}_newid"), &formulas, &mut made);
                }
            }
        }
        out.extend(made.into_iter().filter(|m| !there.contains(m)).map(|m| json!({"op": "create", "space": op["space"], "id": m, "node": {"kind": "state", "value": ""}})));
        out.push(op);
    }
    *ops = out;
}

/// All of the above that need to know the world the program goes into.
pub fn settle(ops: &mut Vec<J>, library: &Map<String, J>, nodes: &Map<String, J>) {
    single(ops);
    changes(ops, library);
    steady(ops, nodes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use medium_kernel::{World, apply_batch, project};

    #[test]
    fn slips_with_one_reading_are_put_right() {
        let mut ops = vec![
            json!({"op": "create", "space": "a", "id": "i", "node": {"kind": "icon", "name": ["if", ["eq", "mouse", "x"], "calendar-days", "mouse-cursor-thing"], "color": "287F83", "size": 12}}),
            json!({"op": "create", "space": "a", "id": "s", "node": {"kind": "state", "value": ["reverse", ["sort", ["list", 3, 1, 2]]]}}),
            json!({"op": "create", "space": "a", "id": "t", "node": {"kind": "text", "text": "287F83", "size": 12, "color": ["ink"]}}),
        ];
        tidy(&mut ops);
        // the word compared with is not an icon's name, and text that looks like a colour is text
        assert_eq!(ops[0]["node"]["name"][1], json!(["eq", "mouse", "x"]));
        assert_eq!(ops[0]["node"]["color"], "#287F83");
        assert_eq!(ops[2]["node"]["text"], "287F83");
        ops.truncate(2);
        ops.insert(0, json!({"op": "space", "space": "a"}));
        let (w, faults) = apply_batch(&World::empty(), &ops).unwrap();
        assert!(faults.is_empty(), "{faults:?}");
        assert_eq!(project(w.space("a").unwrap(), &w.library, 0.0).unwrap().get("s", "value").unwrap().to_json(), json!([3, 2, 1]));
    }

    #[test]
    fn a_record_that_is_not_there_shows_as_a_blank() {
        let visit = json!(["get", ["@", "visits", "value"], ["find", ["@", "visits", "value"], "v", ["eq", ["get", ["var", "v"], 0], "p9"]]]);
        let ops = vec![
            json!({"op": "create", "space": "a", "id": "next", "node": {"kind": "text", "text": ["cat", "Next: ", ["get", visit, 1]], "size": 12}}),
            json!({"op": "create", "space": "a", "id": "cost", "node": {"kind": "text", "text": ["cat", "", ["+", 5, ["get", visit, 2]]], "size": 12}}),
            json!({"op": "create", "space": "a", "id": "tags", "node": {"kind": "state", "value": ["len", ["filter", ["get", visit, 3], "t", true]]}}),
            json!({"op": "create", "space": "a", "id": "go", "node": {"kind": "rect", "w": 5, "h": 5, "action": ["set", "picked", ["get", visit, 1]]}}),
        ];
        let before = apply_batch(&World::empty(), &[json!({"op": "space", "space": "a"}),
            json!({"op": "create", "space": "a", "id": "picked", "node": {"kind": "state", "value": ""}}),
            json!({"op": "create", "space": "a", "id": "visits", "node": {"kind": "state", "value": ["list", ["list", "p1", "Monday", 60, ["list"]]]}})]).unwrap().0;
        let (_, faults) = apply_batch(&before, &ops).unwrap();
        assert!(missing_record(&faults.iter().map(|f| f.message.clone()).collect::<Vec<_>>()), "{faults:?}");
        let (w, faults) = apply_batch(&before, &blanks(&ops)).unwrap();
        assert!(faults.is_empty(), "{faults:?}");
        let p = project(w.space("a").unwrap(), &w.library, 0.0).unwrap();
        assert_eq!((p.get("next", "text").unwrap().text(), p.get("cost", "text").unwrap().text(), p.get("tags", "value").unwrap().to_json()), ("Next: ".into(), "5".into(), json!(0)));
        // a press that would store a record that is not there is still refused
        assert!(apply_batch(&w, &[json!({"op": "activate", "space": "a", "id": "go"})]).is_err());
    }

    fn library() -> Map<String, J> {
        serde_json::from_str::<J>(include_str!("../../../worlds/initial.json")).unwrap()["library"].as_object().unwrap().clone()
    }
    fn built(ops: &[J]) -> World {
        let mut w = World::empty();
        w.library = library().into();
        let (w, _) = apply_batch(&w, &[json!({"op": "space", "space": "a"})]).unwrap();
        let mut ops = ops.to_vec();
        settle(&mut ops, &library(), w.space("a").unwrap());
        let (w, faults) = apply_batch(&w, &ops).unwrap();
        assert!(faults.is_empty(), "{faults:?}");
        w
    }
    fn press(w: &World, id: &str) -> World {
        apply_batch(w, &[json!({"op": "activate", "space": "a", "id": id})]).unwrap().0
    }
    fn shows(w: &World, id: &str) -> J {
        project(w.space("a").unwrap(), &w.library, 0.0).unwrap().get(id, "value").unwrap().to_json()
    }

    #[test]
    fn an_action_on_a_menu_runs_when_an_option_is_picked() {
        let w = built(&[
            json!({"op": "create", "space": "a", "id": "filter", "node": {"kind": "state", "value": "All"}}),
            json!({"op": "use", "space": "a", "name": "select", "id": "status", "fields": {"w": 120, "action": ["set", "filter", ["@", "status.value", "value"]]}, "args": {"label": "", "options": ["list", "All", "Open", "Closed"], "selected": 0}}),
        ]);
        // answered again in a repair, the new action is the one that counts
        let menu = |to: &str| json!({"op": "use", "space": "a", "name": "select", "id": "m", "fields": {"action": ["set", to, 1]}, "args": {}});
        let mut twice = vec![menu("old")];
        changes(&mut twice, &library());
        twice[0] = menu("new");
        changes(&mut twice, &library());
        assert!(twice.len() == 2 && twice[1].to_string().contains("\"new\""));
        let w = press(&press(&w, "status.button"), "status.item.1");
        assert_eq!((shows(&w, "filter"), shows(&w, "status.open")), (json!("Open"), json!(false)));
    }

    #[test]
    fn a_new_record_keeps_one_id_through_the_whole_action() {
        let w = built(&[
            json!({"op": "create", "space": "a", "id": "items", "node": {"kind": "state", "value": ["list", ["list", "p0", "Box"]]}}),
            json!({"op": "create", "space": "a", "id": "moves", "node": {"kind": "state", "value": ["list"]}}),
            json!({"op": "create", "space": "a", "id": "open", "node": {"kind": "state", "value": ""}}),
            json!({"op": "create", "space": "a", "id": "next", "node": {"kind": "state", "value": ["cat", "p", ["len", ["@", "items", "value"]]]}}),
            json!({"op": "create", "space": "a", "id": "add", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["if", true, ["do", ["set", "items", ["append", ["@", "items", "value"], ["list", ["@", "next", "value"], "Tape"]]], ["set", "moves", ["append", ["@", "moves", "value"], ["list", "m", ["@", "next", "value"]]]], ["set", "open", ["@", "next", "value"]]]]}}),
        ]);
        let w = press(&press(&w, "add"), "add");
        assert_eq!(shows(&w, "items"), json!([["p0", "Box"], ["p1", "Tape"], ["p2", "Tape"]]));
        assert_eq!((shows(&w, "moves"), shows(&w, "open")), (json!([["m", "p1"], ["m", "p2"]]), json!("p2")));
    }

    #[test]
    fn a_state_and_a_text_box_with_one_id_become_the_box() {
        let w = built(&[
            json!({"op": "create", "space": "a", "id": "query", "node": {"kind": "state", "value": "tape"}}),
            json!({"op": "use", "space": "a", "name": "field", "id": "query", "args": {"label": "Search", "value": "", "placeholder": "Name"}}),
            json!({"op": "create", "space": "a", "id": "said", "node": {"kind": "text", "size": 12, "text": ["cat", "for ", ["@", "query", "value"]]}}),
            json!({"op": "create", "space": "a", "id": "clear", "node": {"kind": "rect", "w": 9, "h": 9, "action": ["set", "query", ""]}}),
        ]);
        let said = |w: &World| project(w.space("a").unwrap(), &w.library, 0.0).unwrap().get("said", "text").unwrap().text();
        assert_eq!((said(&w), said(&press(&w, "clear"))), ("for tape".to_string(), "for ".to_string()));
    }

    #[test]
    fn a_field_that_does_not_exist_is_not_hidden_by_a_blank() {
        let wrong = vec![json!({"op": "create", "space": "a", "id": "t", "node": {"kind": "text", "size": 12, "text": ["get", ["list", "x", "y"], "decisions.action", "Decision recorded"]}})];
        let w = apply_batch(&World::empty(), &[json!({"op": "space", "space": "a"})]).unwrap().0;
        let (_, faults) = apply_batch(&w, &blanks(&wrong)).unwrap();
        assert!(faults.iter().any(|f| f.message.contains("decisions.action")), "{faults:?}");
    }
}
