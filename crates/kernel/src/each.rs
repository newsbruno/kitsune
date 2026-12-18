//! Repetition. A group with `each` (a list) is a template: the group and everything in it are
//! projected once per item. The world stores the template; copies exist only in the projection,
//! as `row.0`, `row.1` and `member.0`, `member.1`, each with `["item"]` and `["index"]` filled in.
//! Under the template's own id there remains an invisible state holding the list.
//!
//! Inside a template `["item"]` is the current item of the nearest repeated group and
//! `["index"]` its position; `["item", "group"]` and `["index", "group"]` name an outer one.
//! A copy cannot be stored, so behaviour inside a template sets state outside it: a selected
//! index, or the list itself with `put`.
use crate::{Ambient, J, Map, Reject, layout::Estimate, project_flat};
use serde_json::json;
use std::collections::HashSet;

pub const MAX_ITEMS: usize = crate::expr::MAX_LIST;

fn parent_of<'a>(nodes: &'a Map<String, J>, id: &str) -> Option<&'a str> {
    nodes.get(id).and_then(|n| n["in"].as_str())
}

/// A member's field value for copy `i` of group `g`: names of fellow members point at the same
/// copy, and item and index are filled in unless they belong to a template nested inside.
fn copy(j: &J, g: &str, i: usize, mine: &HashSet<&str>, bind_bare: bool) -> J {
    match j {
        J::Array(a) => {
            let op = a.first().and_then(J::as_str).unwrap_or("");
            let named = a.get(1).and_then(J::as_str);
            match (op, a.len(), named) {
                ("item", 1, _) if bind_bare => json!(["get", ["@", g, "value"], i]),
                ("index", 1, _) if bind_bare => json!(i),
                ("item", 2, Some(n)) if n == g => json!(["get", ["@", g, "value"], i]),
                ("index", 2, Some(n)) if n == g => json!(i),
                // an inner template named by its stored id: point at this copy of it
                ("item" | "index", 2, Some(n)) if mine.contains(n) => json!([op, format!("{n}.{i}")]),
                ("@" | "set", 3, Some(n)) if mine.contains(n) => json!([op, format!("{n}.{i}"), copy(&a[2], g, i, mine, bind_bare)]),
                _ => J::Array(a.iter().map(|x| copy(x, g, i, mine, bind_bare)).collect()),
            }
        }
        other => other.clone(),
    }
}

/// The fields of one member for copy `i` of group `g`. `is_self`: it is the template itself; `is_template`: it is
/// another one, nested inside; `ours`: bare item and index in it are this template's.
pub(crate) fn member<'a>(fields: impl Iterator<Item = (&'a String, &'a J)>, is_self: bool, is_template: bool, ours: bool, g: &str, i: usize, mine: &HashSet<&str>) -> Map<String, J> {
    let mut out = Map::new();
    for (k, v) in fields {
        if is_self && k == "each" {
            continue;
        }
        let v = match (k.as_str(), v.as_str()) {
            // the copy of the template sits where the template sat
            ("in", _) if is_self => v.clone(),
            ("in" | "from" | "to" | "edit", Some(n)) if mine.contains(n) => json!(format!("{n}.{i}")),
            ("kind" | "space" | "of" | "source", _) => v.clone(),
            // a template nested inside this one reads this item only in its `each`; its other fields belong to
            // its own items and keep their bare item and index
            _ => copy(v, g, i, mine, ours && (!is_template || k == "each")),
        };
        out.insert(k.clone(), v);
    }
    out
}

/// The last space unrolled on this thread, and what it gave. Unrolling depends on the stored entities and the
/// library (and on the clock only when something outside the templates reads it), never on the pointer, the
/// window or what has focus. A window re-projects on every hover change and keystroke; this keeps those from
/// redoing the unrolling, which costs several projections.
struct Last {
    nodes: Map<String, J>,
    library: Map<String, J>,
    /// The clock value it was made at, when the result depends on the clock.
    time: Option<f64>,
    /// Whether templates without items were checked as well.
    checked: bool,
    result: Option<Map<String, J>>,
}

thread_local! {
    static LAST: std::cell::RefCell<Option<Last>> = const { std::cell::RefCell::new(None) };
}

/// The space with every repeated group unrolled, or None when there is nothing to repeat.
/// `check`: also check templates that have no items yet, as if they had one. A commit asks for this, so a
/// mistake in a template surfaces before data arrives; drawing what is already stored does not need it.
pub fn unroll(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, check: bool) -> Result<Option<Map<String, J>>, Reject> {
    if !nodes.values().any(|n| n.get("each").is_some()) {
        return Ok(None);
    }
    let hit = LAST.with(|l| l.borrow().as_ref().filter(|c| (c.checked || !check) && c.time.is_none_or(|t| t == time) && c.nodes == *nodes && c.library == *library).map(|c| c.result.clone()));
    if let Some(result) = hit {
        return Ok(result);
    }
    let mut timed = false;
    let result = unroll_as(nodes, library, time, false, check, &mut timed)?;
    LAST.with(|l| *l.borrow_mut() = Some(Last { nodes: nodes.clone(), library: library.clone(), time: timed.then_some(time), checked: check, result: result.clone() }));
    Ok(result)
}

/// Each entity's chain of holders, nearest first (at most 64 long).
fn chains(nodes: &Map<String, J>) -> std::collections::HashMap<&str, Vec<&str>> {
    nodes.keys().map(|id| {
        let mut chain = vec![];
        let mut up = parent_of(nodes, id);
        while let Some(g) = up.filter(|_| chain.len() < 64) {
            chain.push(g);
            up = parent_of(nodes, g);
        }
        (id.as_str(), chain)
    }).collect()
}

/// `probe`: checking a template that has no items yet, as if it had one. A list that cannot be computed
/// in such a stand-in copy is not an error; only mistakes in how the template is written are.
/// `timed` is set when a list was evaluated in a projection that reads the clock.
fn unroll_as(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, probe: bool, check: bool, timed: &mut bool) -> Result<Option<Map<String, J>>, Reject> {
    if !nodes.values().any(|n| n.get("each").is_some()) {
        return Ok(None);
    }
    let mut current = nodes.clone();
    let mut done: HashSet<String> = HashSet::new();
    for _round in 0..6 {
        let waiting: Vec<String> = current.iter().filter(|(id, n)| n.get("each").is_some() && !done.contains(*id)).map(|(id, _)| id.clone()).collect();
        if waiting.is_empty() {
            return Ok(Some(current));
        }
        // this round: templates not inside another waiting template. Their lists are evaluated in a
        // copy of the space without any waiting template's members, since those cannot be projected yet.
        // every entity's holders, once per round, instead of walking the chain for each question below
        let up = chains(&current);
        let within = |root: &str| -> Vec<String> { current.keys().filter(|id| up[id.as_str()].contains(&root)).cloned().collect() };
        let waiting_set: HashSet<&str> = waiting.iter().map(String::as_str).collect();
        let inside_waiting: HashSet<String> = current.keys().filter(|id| up[id.as_str()].iter().any(|g| waiting_set.contains(g))).cloned().collect();
        let now: Vec<&String> = waiting.iter().filter(|g| !inside_waiting.contains(*g)).collect();
        // a waiting template itself is reduced to the state it will leave behind: just its list
        let anchor = |node: &J| json!({"kind": "state", "value": node["each"]});
        let stripped: Map<String, J> = current.iter().filter(|(id, _)| !inside_waiting.contains(*id)).map(|(k, v)| (k.clone(), if waiting.contains(k) { anchor(v) } else { v.clone() })).collect();
        let p = project_flat(&stripped, library, time, &Estimate, &Ambient::default())?;
        *timed |= p.uses_time;
        let build = |at_least: usize| -> Result<Map<String, J>, Reject> {
        let mut next = Map::new();
        let skip: HashSet<String> = now.iter().flat_map(|g| within(g)).collect();
        for (id, node) in &current {
            if skip.contains(id) {
                continue;
            }
            if !now.contains(&id) {
                next.insert(id.clone(), node.clone());
                continue;
            }
            next.insert(id.clone(), anchor(node));
            let count = match p.get(id, "value") {
                Some(crate::Value::List(l)) => l.len().max(at_least),
                Some(crate::Value::Fault(_)) if probe => at_least.max(1),
                Some(crate::Value::Fault(m)) => return Err(Reject::new("invalid_value", format!("each could not be evaluated: {m}")).at(format!("{id}.each"))),
                _ => return Err(Reject::new("invalid_value", "each must be a list").at(format!("{id}.each"))),
            };
            if count > MAX_ITEMS {
                return Err(Reject::new("limit", format!("a group repeats at most {MAX_ITEMS} times, this list has {count}")).at(format!("{id}.each")));
            }
            // the template is the group itself followed by everything inside it
            let mut mine_owned = vec![id.clone()];
            mine_owned.extend(within(id));
            let mine: HashSet<&str> = mine_owned.iter().map(String::as_str).collect();
            // for each member: whether it is a template itself, and whether bare item and index in it are this
            // template's (they belong to the nearest enclosing template; for a template, the one around it)
            let is_each = |e: &str| current.get(e).is_some_and(|n| n.get("each").is_some());
            let roles: Vec<(bool, bool)> = mine_owned.iter().map(|m| {
                let is_template = m != id && is_each(m);
                let chain = &up[m.as_str()];
                let around = if is_template { chain.iter().copied().find(|g| is_each(g)) } else if is_each(m) { Some(m.as_str()) } else { chain.iter().copied().find(|g| is_each(g)) };
                (is_template, around == Some(id.as_str()))
            }).collect();
            for i in 0..count {
                for (m, &(is_template, ours)) in mine_owned.iter().zip(&roles) {
                    let fields = current[m].as_object().into_iter().flatten();
                    next.insert(format!("{m}.{i}"), J::Object(member(fields, m == id, is_template, ours, id, i, &mine)));
                }
            }
            if next.len() > crate::MAX_ENTITIES {
                return Err(Reject::new("limit", format!("repetition would make more than {} entities", crate::MAX_ENTITIES)).at(format!("{id}.each")));
            }
        }
        Ok(next)
        };
        let next = build(0)?;
        // a template with no items yet is still checked, as if it had one: otherwise a mistake in it
        // would only surface when data arrives
        let empty = check && now.iter().any(|g| matches!(p.get(g, "value"), Some(crate::Value::List(l)) if l.is_empty()));
        if empty {
            // the probe may still hold templates nested inside this one: unroll those too before checking
            let probe = build(1)?;
            let probe = unroll_as(&probe, library, time, true, true, &mut false)?.unwrap_or(probe);
            project_flat(&probe, library, time, &Estimate, &Ambient::default())?;
        }
        done.extend(now.iter().map(|g| (*g).clone()));
        current = next;
    }
    Err(Reject::new("limit", "repeated groups nest more than five deep"))
}
