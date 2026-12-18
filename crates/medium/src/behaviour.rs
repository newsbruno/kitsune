//! The behaviour audit: presses every control and types into every input on a copy of the world, at
//! engine speed, and reports what a person would find broken. Nothing is committed.
use medium_kernel::{World, apply_batch, describe_action, project};
use serde_json::{Value as J, json};
use std::collections::{HashMap, HashSet};

/// Names an expression reads: every ["@", name, field].
fn reads(j: &J, out: &mut HashSet<String>) {
    if let J::Array(a) = j {
        if a.len() == 3 && a[0] == "@" {
            if let Some(n) = a[1].as_str() {
                out.insert(n.to_string());
            }
        }
        a.iter().for_each(|x| reads(x, out));
    }
}

/// States a behaviour writes, read statically: ["set", target, ...] anywhere in it.
fn writes(j: &J, out: &mut Vec<String>) {
    if let J::Array(a) = j {
        if a.len() == 3 && a[0] == "set" {
            if let Some(n) = a[1].as_str() {
                out.push(n.to_string());
            }
        }
        a.iter().for_each(|x| writes(x, out));
    }
}

/// Whether an action reads `target` anywhere except in computing the target's own new value: a value set
/// in one step and read in a later step of the same action is in use.
fn reads_besides_own_update(j: &J, target: &str) -> bool {
    match j {
        J::Array(a) if a.len() == 3 && a[0] == "set" && a[1] == target => false,
        J::Array(a) if a.len() == 3 && a[0] == "@" && a[1] == target => true,
        J::Array(a) => a.iter().any(|x| reads_besides_own_update(x, target)),
        _ => false,
    }
}

/// The id a repeated copy was made from: "row.3" -> ("row", Some(3)).
fn copy_of(id: &str) -> (&str, Option<usize>) {
    match id.rsplit_once('.') {
        Some((base, n)) if n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() => (base, n.parse().ok()),
        _ => (id, None),
    }
}

// An editor can require opening a screen, selecting a row and opening a
// menu. For a hidden control that failed on empty data, replay only visible
// actions that set its visibility dependencies, on a disposable world.
fn reveal(w:&World,space:&str,id:&str,depth:u8,budget:&mut usize)->Option<World>{
    let nodes=w.space(space).ok()?;
    let p=project(nodes,&w.library,0.).ok()?;
    let e=*p.index.get(id)?;
    if !p.hidden(e){return Some(w.clone())}
    if depth==0 || *budget==0{return None}
    let shown=p.nodes();
    let mut deps=HashSet::new();
    let mut at=Some(e);
    let mut screen=None;
    for _ in 0..64{
        let Some(g)=at else{break};
        if p.field(g,"show").is_some_and(|v|!v.truthy()){
            // Resolve the outer gate first. Otherwise unrelated tabs and
            // fields can exhaust the search before we reach the editor.
            deps.clear();
            let condition=&shown.get(&p.ids[g])?["show"];
            reads(condition,&mut deps);
            if condition[0]=="eq" && condition[1][1]=="screen"{
                screen=condition[2].as_str();
            }
        }
        at=p.parent[g];
    }
    for _ in 0..3 {
        let mut extra=HashSet::new();
        for key in &deps{
            if let Some(v)=nodes.get(key){reads(&v["value"],&mut extra);}
        }
        let before=deps.len();
        deps.extend(extra);
        if deps.len()==before{break}
    }
    let mut choices=vec![];
    for (i,name) in p.ids.iter().enumerate(){
        if p.hidden(i) || copy_of(name).1.is_some_and(|n|n!=0){continue}
        if let Some(field)=shown.get(name).and_then(|n|n["edit"].as_str()){
            if deps.contains(field) && nodes.get(field).is_some_and(|n|n["value"].is_string()){
                choices.push((1,json!({"op":"patch","space":space,"id":field,"fields":{"value":"1"}})));
            }
        }
        let Some(action)=&p.action(i) else{continue};
        let mut changes=vec![];
        writes(action,&mut changes);
        // Never synthesize records or touch workers to make a test pass.
        if changes.is_empty() || !changes.iter().all(|k|deps.contains(k) &&
            nodes.get(k).is_some_and(|n|n["kind"]=="state" && !n["value"].is_array())){continue}
        if screen.is_some_and(|s|action[0]=="set" && action[1]=="screen" && action[2]!=s){continue}
        let priority=if action[0]=="set" && action[1]=="screen"{8}
            else if changes.len()>1{4}else{0};
        choices.push((priority,json!({"op":"activate","space":space,"id":name})));
    }
    choices.sort_by_key(|(score,_)|std::cmp::Reverse(*score));
    for (_,op) in choices{
        if *budget==0{break}
        let Ok((next,faults))=apply_batch(w,&[op]) else{*budget-=1;continue};
        *budget-=1;
        if faults.is_empty() && next.space(space).ok()!=Some(nodes){
            if let Some(open)=reveal(&next,space,id,depth-1,budget){return Some(open)}
        }
    }
    None
}

/// Controls that are saved into a record already there without showing what it holds: the choice always starts in
/// the same place, so whoever opens a record sees a wrong value, and saving any other field writes it over the right
/// one. (The worst fault found in the trials of 16 December 2026.) Each with the list it is saved to.
pub fn loose_controls(nodes: &serde_json::Map<String, J>) -> Vec<(String, String)> {
    let actions = || nodes.iter().filter_map(|(k, n)| n["action"].as_array().map(|_| (k, &n["action"])));
    /// The states a value is, passed through as it stands: not what it is compared, added or joined with.
    fn passes(j: &J, nodes: &serde_json::Map<String, J>, deep: usize, out: &mut HashSet<String>) {
        let Some(a) = j.as_array().filter(|_| deep < 10) else { return };
        match a.first().and_then(J::as_str) {
            Some("@") => {
                if let Some(n) = a.get(1).and_then(J::as_str) {
                    if out.insert(n.to_string()) {
                        if let Some(s) = nodes.get(n).filter(|s| s["kind"] == "state") {
                            passes(&s["value"], nodes, deep + 1, out);
                        }
                    }
                }
            }
            Some("get") => a.iter().skip(1).take(2).for_each(|x| passes(x, nodes, deep, out)),
            Some("if") => a.iter().skip(2).for_each(|x| passes(x, nodes, deep, out)),
            Some("list" | "trim" | "number" | "round" | "max" | "lower") => a.iter().skip(1).for_each(|x| passes(x, nodes, deep, out)),
            _ => {}
        }
    }
    /// What is put into a record that is there, in anything an action sets.
    fn put<'a>(j: &'a J, list: Option<&'a str>, out: &mut Vec<(&'a str, &'a J)>) {
        let Some(a) = j.as_array() else { return };
        match (a.first().and_then(J::as_str), list) {
            (Some("set"), _) if a.len() == 3 => return put(&a[2], a[1].as_str(), out),
            (Some("append"), Some(_)) => return put(&a[1], list, out),
            (Some("put"), Some(l)) if a.len() == 4 => out.push((l, &a[3])),
            _ => {}
        }
        a.iter().skip(1).for_each(|x| put(x, list, out));
    }
    let mut out: Vec<(String, String)> = vec![];
    for (by, action) in actions() {
        let mut saved = vec![];
        put(action, None, &mut saved);
        for (list, value) in saved.into_iter().filter(|s| nodes.get(s.0).is_some_and(|n| n["shape"][0] == "list")) {
            let mut from = HashSet::new();
            passes(value, nodes, 0, &mut from);
            for state in from {
                let Some((part, "selected" | "on")) = state.split_once('.') else { continue };
                let plain = nodes.get(&state).is_some_and(|n| !n["value"].is_array());
                // another action that sets it fills it in when a record is opened
                let filled = || actions().any(|(k, a)| k.split('.').next() != Some(part) && { let mut w = vec![]; writes(a, &mut w); w.contains(&state) });
                if by.split('.').next() != Some(part) && plain && !filled() && !out.iter().any(|o| o.0 == part) {
                    out.push((part.to_string(), format!("is saved into a record of '{list}' but does not show what that record holds: it always starts at the same choice, and saving writes that over the record. Give its {} an expression that reads the open record", state.rsplit('.').next().unwrap_or("value"))));
                }
            }
        }
    }
    out.sort();
    out
}

/// The text boxes nobody can type into: one whose text is kept inside a repeated group, whose copies cannot be
/// stored, and one that never shows, when no other box types into the same place.
pub fn shut_inputs(nodes: &serde_json::Map<String, J>) -> Vec<(String, String)> {
    let above = |id: &str| {
        let (mut chain, mut at) = (vec![], Some(id.to_string()));
        while let Some(i) = at.filter(|_| chain.len() < 64) {
            at = nodes.get(&i).and_then(|n| n["in"].as_str()).map(str::to_string);
            chain.push(i);
        }
        chain
    };
    let boxes: Vec<(&String, &str)> = nodes.iter().filter_map(|(k, n)| Some((k, n["edit"].as_str()?))).collect();
    let shut = |id: &str| nodes[id]["show"].to_string().contains("[\"focus\"]") || above(id).iter().any(|g| nodes.get(g).is_some_and(|n| n["show"] == false));
    let mut out = vec![];
    for (id, target) in &boxes {
        if let Some(g) = above(target).into_iter().find(|g| nodes.get(g).is_some_and(|n| n.get("each").is_some())) {
            out.push((id.to_string(), format!("what is typed goes to '{target}', which sits inside the repeated group '{g}': a copy cannot be stored, so typing is refused. Take the box out of '{g}', and say which record it belongs to with the selected id")));
        } else if shut(id) && boxes.iter().filter(|b| b.1 == *target).all(|b| shut(b.0)) {
            out.push((id.to_string(), format!("nobody can type here: it is hidden (a show that is false, or that waits for focus), and no other box types into '{target}'")));
        }
    }
    out
}

pub fn audit(w: &World, space: &str) -> Result<J, medium_kernel::Reject> {
    let nodes = w.space(space)?;
    let p = project(nodes, &w.library, 0.0)?;
    let shown = p.nodes();
    let baseline: HashSet<String> = p.faults.iter().map(|f| f.at.clone()).collect();

    // who reads what: displays and values read in their fields; behaviours read in theirs
    let mut read_by: HashMap<String, HashSet<String>> = HashMap::new();
    let answer_worker = nodes.values().any(|n| n["kind"] == "worker");
    for (id, n) in shown.iter() {
        for (k, v) in n.as_object().into_iter().flatten() {
            let mut r = HashSet::new();
            reads(v, &mut r);
            let _ = k;
            for name in r {
                read_by.entry(name).or_default().insert(copy_of(id).0.to_string());
            }
        }
    }
    let seen_by_other = |target: &str, writer: &str| -> bool {
        if target.contains('.') && nodes.get(copy_of(target).0).is_none() {
            // a member of a part or worker: the engine or the part reads it
            return true;
        }
        if answer_worker && nodes.get(target).is_some_and(|n| n.get("shape").is_some()) {
            return true;
        }
        read_by.get(target).is_some_and(|who| who.iter().any(|w| w != copy_of(writer).0))
    };

    let mut broken = vec![];
    let mut reveal_budget=16;
    let mut idle = vec![];
    let mut unseen = vec![];
    let mut dead_inputs = vec![];
    let mut roles = vec![];
    let mut controls = 0;
    let screens: Vec<String> = nodes.get("screen").and_then(|s| s["shape"].as_array()).filter(|a| a.first().and_then(J::as_str) == Some("one")).map(|a| a[1..].iter().filter_map(J::as_str).map(str::to_string).collect()).unwrap_or_default();
    let mut reached: HashSet<String> = nodes.get("screen").and_then(|s| s["value"].as_str()).map(|s| [s.to_string()].into()).unwrap_or_default();

    for (e, id) in p.ids.iter().enumerate() {
        // one copy of each repeated row is enough, except where the copies lead to different screens: a menu
        // written as a list of tabs
        if copy_of(id).1.is_some_and(|i| i > 0) {
            if reached.len() < screens.len() && copy_of(id).1.is_some_and(|i| i < 24) && p.action(e).is_some_and(|a| a.to_string().contains("\"screen\"")) {
                let there = apply_batch(w, &[json!({"op": "activate", "space": space, "id": id})]).ok();
                reached.extend(there.as_ref().and_then(|(n, _)| n.space(space).ok()).and_then(|n| n.get("screen")).and_then(|s| s["value"].as_str()).map(str::to_string));
            }
            continue;
        }
        let Some(action) = p.action(e).filter(|a| a.is_array()) else { continue };
        controls += 1;
        match action[0].as_str() {
            Some("go") => {
                let to = p.destination(&action[1], &w.library).unwrap_or_default();
                let to = to.as_str();
                if !w.spaces.contains_key(to) {
                    broken.push(json!({"id": id, "does": describe_action(&action), "problem": format!("opens the space {to}, which does not exist")}));
                }
                continue;
            }
            Some("choose") => continue,
            _ => {}
        }
        let press=[json!({"op":"activate","space":space,"id":id})];
        let mut tested=apply_batch(w,&press);
        let mut opened=None;
        if p.hidden(e) && tested.as_ref().is_err_and(|r|r.message.contains("outside a list of 0")) && reveal_budget>0{
            opened=reveal(w,space,id,4,&mut reveal_budget);
            if let Some(ready)=&opened{tested=apply_batch(ready,&press);}
        }
        match tested {
            Err(r) => broken.push(json!({"id": id, "does": describe_action(&action), "problem": r.message})),
            Ok((next, faults)) => {
                let new: Vec<String> = faults.iter().filter(|f| f.at.starts_with(&format!("{space}/")) && !baseline.contains(f.at.trim_start_matches(&format!("{space}/")))).map(|f| format!("{}: {}", f.at, f.message)).take(3).collect();
                if !new.is_empty() {
                    broken.push(json!({"id": id, "does": describe_action(&action), "problem": format!("pressing it leaves faults: {}", new.join("; "))}));
                }
                let after = next.space(space).ok();
                if after == opened.as_ref().and_then(|v|v.space(space).ok()).or(Some(nodes)) {
                    // nothing changed: either a condition is false now, or it writes what is already there
                    let wrote = p.run_behaviour(&action, &w.library, None, None).map(|w| !w.is_empty()).unwrap_or(false);
                    if !wrote {
                        idle.push(json!({"id": id, "does": describe_action(&action)}));
                    }
                }
                if let Some(s) = after.and_then(|n| n.get("screen")).and_then(|s| s["value"].as_str()) {
                    reached.insert(s.to_string());
                }
                let mut ws = vec![];
                writes(&action, &mut ws);
                let lost: Vec<String> = ws.into_iter().filter(|t| t != "screen" && !seen_by_other(t, id) && !reads_besides_own_update(&action, t)).collect::<HashSet<_>>().into_iter().collect();
                if !lost.is_empty() {
                    unseen.push(json!({"id": id, "does": describe_action(&action), "problem": format!("writes {} but nothing shows or uses it", lost.join(", "))}));
                }
            }
        }
    }

    for (id, problem) in loose_controls(nodes) {
        dead_inputs.push(json!({"id": id, "problem": problem}));
    }
    for (id, problem) in shut_inputs(nodes) {
        let target = nodes[&id]["edit"].as_str().unwrap_or("").to_string();
        if problem.contains("repeated") || seen_by_other(&target, &id) {
            dead_inputs.push(json!({"id": id, "problem": problem}));
        }
    }
    // inputs: typing must land somewhere something else uses
    for (id, n) in shown.iter() {
        if copy_of(id).1.is_some_and(|i| i > 0) {
            continue;
        }
        let target = match &n["edit"] {
            J::String(t) => Some(t.clone()),
            J::Array(_) => { let mut ws = vec![]; writes(&n["edit"], &mut ws); ws.into_iter().next() }
            _ => None,
        };
        let Some(target) = target else { continue };
        controls += 1;
        // a plain edit names a state and the window writes it directly; an edit behaviour runs like a click
        let behaviour_edit = n["edit"].is_array();
        if let Some(r) = behaviour_edit.then(|| apply_batch(w, &[json!({"op": "activate", "space": space, "id": id, "typed": "sample text"})]).err()).flatten() {
            broken.push(json!({"id": id, "does": format!("typing changes {target}"), "problem": r.message}));
        } else if !seen_by_other(&target, id) {
            dead_inputs.push(json!({"id": id, "problem": format!("what is typed goes to {target}, which nothing else uses")}));
        }
    }

    // declared roles keep their promise
    let parent_of = |id: &str| shown.get(id).and_then(|n| n["in"].as_str()).map(str::to_string);
    let has_up = |id: &str, f: &dyn Fn(&J) -> bool| {
        let mut at = Some(id.to_string());
        let mut steps = 0;
        while let Some(i) = at {
            if shown.get(&i).is_some_and(|n| f(n)) {
                return true;
            }
            steps += 1;
            if steps > 64 {
                break;
            }
            at = parent_of(&i);
        }
        false
    };
    let has_down = |id: &str, f: &dyn Fn(&J) -> bool| {
        let mut frontier = vec![id.to_string()];
        let mut seen = HashSet::new();
        while let Some(g) = frontier.pop() {
            if !seen.insert(g.clone()) {
                continue;
            }
            if shown.get(&g).is_some_and(|n| f(n)) {
                return true;
            }
            frontier.extend(shown.iter().filter(|(_, n)| n["in"] == g.as_str()).map(|(k, _)| k.clone()));
        }
        false
    };
    // whether a stored entity sits inside `group`, by its `in` chain
    let is_inside = |k: &str, group: &str| {
        let mut at = Some(k.to_string());
        for _ in 0..66 {
            let Some(i) = at else { return false };
            if i == group {
                return true;
            }
            at = nodes.get(&i).and_then(|n| n["in"].as_str()).map(str::to_string);
        }
        false
    };
    for (id, n) in shown.iter() {
        if copy_of(id).1.is_some_and(|i| i > 0) {
            continue;
        }
        let Some(role) = n["role"].as_str() else { continue };
        let problem = match role {
            "button" if !has_up(id, &|n| n.get("action").is_some()) => Some("is a button, but nothing happens when it is pressed: give it or its group an action"),
            "input" if !has_down(id, &|n| n.get("edit").is_some()) => Some("is an input, but nothing in it takes typing: give a text an edit"),
            // repeated rows are already unrolled in what is shown: their copies (row.0, row.1...) are the evidence
            "list" if !has_down(id, &|n| n.get("each").is_some()) && !nodes.iter().any(|(k, n)| n.get("each").is_some() && is_inside(k, id)) => Some("is a list, but nothing in it repeats over records: give a group each"),
            "nav" if !has_down(id, &|n| n.get("action").is_some_and(|a| a.to_string().contains("\"screen\"") || a.to_string().contains("[\"go\""))) => Some("is navigation, but nothing in it changes the screen or opens a space"),
            "menu" if n.get("show").is_none() => Some("is a menu, but it has no show to open and close it"),
            _ => None,
        };
        if let Some(m) = problem {
            roles.push(json!({"id": id, "role": role, "problem": m}));
        }
    }
    let unreachable: Vec<&String> = screens.iter().filter(|s| !reached.contains(*s)).collect();
    let problems = broken.len() + unseen.len() + dead_inputs.len() + roles.len() + unreachable.len();
    Ok(json!({"space": space, "controls": controls, "problems": problems, "broken": broken, "unseen": unseen, "dead_inputs": dead_inputs, "roles": roles, "unreachable_screens": unreachable, "idle_now": idle}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audit_opens_hidden_editor_before_testing_a_selection(){
        let mut w=World::empty();
        w.spaces.insert("t".into(),json!({
            "selected":{"kind":"state","value":false},
            "value":{"kind":"state","value":0},
            "hits":{"kind":"state","value":["if",["@","selected","value"],["list",5],["list"]]},
            "open":{"kind":"text","x":1,"y":1,"text":"Select","action":["set","selected",true]},
            "form":{"kind":"group","layout":"column","x":10,"y":30,"w":200,"h":100,"show":["gt",["len",["@","hits","value"]],0]},
            "save":{"kind":"text","in":"form","text":"Save","action":["set","value",["get",["@","hits","value"],0]]},
            "bad":{"kind":"text","in":"form","text":"Bad","action":["set","value",["get",["@","hits","value"],3]]}
        }));
        let r=audit(&w,"t").unwrap();
        assert_eq!(r["broken"].as_array().unwrap().len(),1,"{r}");
        assert_eq!(r["broken"][0]["id"],"bad");
        assert_eq!(w.space("t").unwrap()["selected"]["value"],false);
    }

    #[test]
    fn the_audit_finds_controls_that_do_not_work() {
        let ops = vec![
            json!({"op": "space", "space": "t"}),
            json!({"op": "create", "space": "t", "id": "items", "node": {"kind": "state", "value": ["list"]}}),
            json!({"op": "create", "space": "t", "id": "count", "node": {"kind": "state", "value": 0}}),
            json!({"op": "create", "space": "t", "id": "hidden", "node": {"kind": "state", "value": 0}}),
            json!({"op": "create", "space": "t", "id": "note", "node": {"kind": "state", "value": ""}}),
            json!({"op": "create", "space": "t", "id": "shown", "node": {"kind": "text", "x": 0, "y": 0, "text": ["cat", "Count ", ["@", "count", "value"]]}}),
            json!({"op": "create", "space": "t", "id": "good", "node": {"kind": "text", "x": 0, "y": 20, "text": "Add", "action": ["set", "count", ["+", ["@", "count", "value"], 1]]}}),
            json!({"op": "create", "space": "t", "id": "faulty", "node": {"kind": "text", "x": 0, "y": 40, "text": "First", "action": ["set", "note", ["get", ["@", "items", "value"], 0]]}}),
            json!({"op": "create", "space": "t", "id": "silent", "node": {"kind": "text", "x": 0, "y": 60, "text": "Bump", "action": ["set", "hidden", ["+", ["@", "hidden", "value"], 1]]}}),
            json!({"op": "create", "space": "t", "id": "typing", "node": {"kind": "text", "x": 0, "y": 80, "text": ["@", "note", "value"], "edit": "note"}}),
            json!({"op": "create", "space": "t", "id": "fake", "node": {"kind": "text", "x": 0, "y": 100, "text": "Save", "role": "button"}}),
        ];
        let (w, _) = apply_batch(&World::empty(), &ops).unwrap();
        let r = audit(&w, "t").unwrap();
        let ids = |k: &str| r[k].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(ids("broken"), vec!["faulty"]);
        assert_eq!(ids("unseen"), vec!["silent"]);
        assert_eq!(ids("dead_inputs"), vec!["typing"], "only the input itself shows what is typed");
        assert_eq!(ids("roles"), vec!["fake"]);
        assert_eq!(r["problems"], 4);
    }

    #[test]
    fn a_menu_written_as_a_list_reaches_every_screen_it_names() {
        let unreachable = |rows: J| {
            let (w, faults) = apply_batch(&World::empty(), &[
                json!({"op": "space", "space": "a"}),
                json!({"op": "create", "space": "a", "id": "screen", "node": {"kind": "state", "shape": ["one", "one", "two", "three"], "value": "one"}}),
                json!({"op": "create", "space": "a", "id": "tab", "node": {"kind": "group", "each": rows, "layout": "row", "w": 90, "h": 30, "action": ["set", "screen", ["get", ["item"], 0]]}}),
                json!({"op": "create", "space": "a", "id": "name", "node": {"kind": "text", "in": "tab", "text": ["get", ["item"], 1], "size": 12}}),
                json!({"op": "create", "space": "a", "id": "now", "node": {"kind": "text", "text": ["@", "screen", "value"], "size": 12, "y": 60}}),
            ]).unwrap();
            assert!(faults.is_empty(), "{faults:?}");
            audit(&w, "a").unwrap()["unreachable_screens"].clone()
        };
        assert_eq!(unreachable(json!(["list", ["list", "one", "One"], ["list", "two", "Two"], ["list", "three", "Three"]])), json!([]));
        // a screen no tab leads to is still found
        assert_eq!(unreachable(json!(["list", ["list", "one", "One"], ["list", "two", "Two"]])), json!(["three"]));
    }

    #[test]
    fn a_box_nobody_can_type_into_is_found() {
        let found = |more: J, show: J| {
            let mut nodes = json!({
                "rows": {"kind": "group", "layout": "column", "each": ["list", 1, 2]},
                "draft": {"kind": "state", "value": ""},
                "says": {"kind": "text", "text": ["@", "draft", "value"], "size": 12},
                "panel": {"kind": "group", "layout": "column", "show": show},
                "box": {"kind": "text", "in": "panel", "text": ["@", "draft", "value"], "edit": "draft", "size": 12}
            });
            nodes.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            shut_inputs(nodes.as_object().unwrap()).into_iter().map(|f| f.0).collect::<Vec<_>>()
        };
        assert!(found(json!({}), json!(["eq", 1, 2])).is_empty());
        assert_eq!(found(json!({}), json!(false)), ["box"]);
        // another box for the same text is enough
        assert!(found(json!({"two": {"kind": "text", "text": "x", "edit": "draft", "size": 12}}), json!(false)).is_empty());
        assert_eq!(found(json!({"draft": {"kind": "state", "in": "rows", "value": ""}}), json!(true)), ["box"]);
    }

    #[test]
    fn a_control_saved_into_a_record_it_does_not_show_is_found() {
        let found = |selected: J, value: J, more: J| {
            let mut nodes = json!({
                "tickets": {"kind": "state", "shape": ["list", ["row", ["id", "text"], ["status", "text"]]], "value": ["list", ["list", "t1", "Open"]]},
                "open": {"kind": "state", "value": 0},
                "status": {"kind": "group", "of": "select.v1"},
                "status.options": {"kind": "state", "value": ["list", "Open", "Solved"]},
                "status.selected": {"kind": "state", "value": selected},
                "status.value": {"kind": "state", "value": ["get", ["@", "status.options", "value"], ["@", "status.selected", "value"]]},
                "save": {"kind": "rect", "action": ["do", ["set", "tickets", ["put", ["@", "tickets", "value"], ["@", "open", "value"], value]]]}
            });
            nodes.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            loose_controls(nodes.as_object().unwrap()).into_iter().map(|f| f.0).collect::<Vec<_>>()
        };
        let record = || json!(["list", "t1", ["@", "status.value", "value"]]);
        assert_eq!(found(json!(0), record(), json!({})), ["status"]);
        // one that reads the open record, one an action fills in, and one that only decides something are fine
        assert!(found(json!(["if", ["eq", ["@", "open", "value"], 0], 0, 1]), record(), json!({})).is_empty());
        assert!(found(json!(0), record(), json!({"row": {"kind": "rect", "action": ["set", "status.selected", 1]}})).is_empty());
        assert!(found(json!(0), json!(["list", "t1", ["if", ["eq", ["@", "status.selected", "value"], 1], "Solved", "Open"]]), json!({})).is_empty());
    }
}
