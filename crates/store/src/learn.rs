//! The world's history as transitions: what the state was, what was asked or done, the operations that
//! answered it, and what the state became. One JSON object per revision, in order, so a model (or a person)
//! can study how the world changes. Nothing here writes to the world.
use crate::{HUMAN, Store, sql};
use medium_kernel::{Reject, World, apply_batch};
use rusqlite::params;
use serde_json::{Map, Value as J, json};

impl Store {
    /// Calls `each` with one transition per revision from `from` on, at most `limit` of them, oldest first.
    /// Only one state is held at a time: the world is replayed forward, so memory stays that of one world
    /// however long the history. With `states`, each transition also carries the spaces it changed in full,
    /// before and after; without, only the entities that changed.
    pub fn transitions(&self, from: i64, limit: i64, states: bool, each: &mut dyn FnMut(J) -> Result<(), Reject>) -> Result<usize, Reject> {
        let head = self.head()?;
        let from = from.clamp(1, head.max(1));
        if head == 0 {
            return Ok(0);
        }
        // what people asked for, to say why an agent's batch was written: (when, space, words)
        let mut q = self.db.prepare("select at, space, text from ask order by id").map_err(sql)?;
        let asks: Vec<(String, String, String)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)?;
        let mut world = self.world_at(from - 1)?;
        let mut q = self.db.prepare("select rev, author, note, ops, at from log where rev >= ?1 order by rev limit ?2").map_err(sql)?;
        let mut rows = q.query(params![from, limit.max(0)]).map_err(sql)?;
        let mut n = 0;
        while let Some(r) = rows.next().map_err(sql)? {
            let (rev, author, note, ops_text, at): (i64, String, String, String, String) = (r.get(0).map_err(sql)?, r.get(1).map_err(sql)?, r.get(2).map_err(sql)?, r.get(3).map_err(sql)?, r.get(4).map_err(sql)?);
            let ops: Vec<J> = serde_json::from_str(&ops_text).map_err(|e| Reject::new("storage", e.to_string()))?;
            let next = apply_batch(&world, &ops)?.0;
            let (changed, counts, spaces) = difference(&world, &next);
            let person = author == HUMAN;
            // a person's intention is the act itself; an agent's is the latest thing a person had asked by then
            let request = if person { None } else { asks.iter().rev().find(|a| a.0 <= at).map(|a| json!({"space": a.1, "text": a.2})) };
            let kind = if ops.iter().all(|o| o["op"] == "activate") { "interaction" } else if person { "edit" } else { "build" };
            let mut line = json!({"rev": rev, "at": at, "author": author, "by": if person { "person" } else { "agent" }, "kind": kind, "note": note, "request": request, "ops": ops, "spaces": spaces, "counts": counts, "changed": changed});
            if states {
                let part = |w: &World| J::Object(spaces_of(w, line["spaces"].as_array().unwrap()));
                let (before, after) = (part(&world), part(&next));
                line["before"] = before;
                line["after"] = after;
            }
            world = next;
            each(line)?;
            n += 1;
        }
        Ok(n)
    }
}

fn spaces_of(w: &World, names: &[J]) -> Map<String, J> {
    names.iter().filter_map(J::as_str).filter_map(|s| w.spaces.get(s).map(|n| (s.to_string(), n.clone()))).collect()
}

/// Every entity that differs between two worlds as "space/id": [before, after] (null where it did not
/// exist), how many were created, removed and changed, and the spaces touched.
fn difference(a: &World, b: &World) -> (J, J, J) {
    let none = Map::new();
    let mut changed = Map::new();
    let (mut created, mut removed, mut altered) = (0, 0, 0);
    let mut spaces = vec![];
    let mut names: Vec<&String> = a.spaces.keys().chain(b.spaces.keys()).collect();
    names.sort();
    names.dedup();
    for s in names {
        let (x, y) = (a.spaces.get(s).and_then(J::as_object).unwrap_or(&none), b.spaces.get(s).and_then(J::as_object).unwrap_or(&none));
        let before = changed.len();
        for (id, old) in x {
            match y.get(id) {
                None => {
                    removed += 1;
                    changed.insert(format!("{s}/{id}"), json!([old, null]));
                }
                Some(new) if new != old => {
                    altered += 1;
                    changed.insert(format!("{s}/{id}"), json!([old, new]));
                }
                _ => {}
            }
        }
        for (id, new) in y {
            if !x.contains_key(id) {
                created += 1;
                changed.insert(format!("{s}/{id}"), json!([null, new]));
            }
        }
        if changed.len() != before || a.spaces.contains_key(s) != b.spaces.contains_key(s) {
            spaces.push(json!(s));
        }
    }
    (J::Object(changed), json!({"created": created, "removed": removed, "changed": altered}), J::Array(spaces))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_reads_back_as_transitions() {
        let mut s = Store::memory(None).unwrap();
        s.commit(&json!({"base": 0, "author": "ada", "ops": [{"op": "space", "space": "a"}, {"op": "create", "space": "a", "id": "n", "node": {"kind": "state", "value": 1}},
            {"op": "create", "space": "a", "id": "b", "node": {"kind": "rect", "x": 0, "y": 0, "w": 40, "h": 20, "action": ["set", "n", ["+", ["@", "n", "value"], 1]]}}]})).unwrap();
        s.commit(&json!({"base": 1, "author": HUMAN, "ops": [{"op": "activate", "space": "a", "id": "b"}]})).unwrap();
        let mut seen = vec![];
        let n = s.transitions(1, 100, true, &mut |t| { seen.push(t); Ok(()) }).unwrap();
        assert_eq!(n, 2);
        assert_eq!((seen[0]["kind"].as_str(), seen[0]["counts"]["created"].as_i64()), (Some("build"), Some(2)));
        // the click: the state before, the act, and the state after, exactly
        let click = &seen[1];
        assert_eq!((click["kind"].as_str(), click["by"].as_str()), (Some("interaction"), Some("person")));
        assert_eq!(click["changed"]["a/n"][0]["value"], 1);
        assert_eq!(click["changed"]["a/n"][1]["value"], 2);
        assert_eq!(click["before"]["a"]["n"]["value"], 1);
        assert_eq!(click["after"]["a"]["n"]["value"], 2);
        // and a later start replays to the same place
        let mut last = vec![];
        s.transitions(2, 1, false, &mut |t| { last.push(t); Ok(()) }).unwrap();
        assert_eq!(last[0]["changed"], click["changed"]);
        assert!(last[0].get("before").is_none());
    }
}
