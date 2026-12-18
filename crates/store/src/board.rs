//! The board: how agents coordinate without prose. Every message is a typed record that points at
//! something in the world, so it is a few dozen bytes and cannot be misread.
//!
//!   claim   SUBJECT          "this space, or this group and everything in it, is mine for now";
//!                            other agents' batches that touch it are refused (the person never is)
//!   release SUBJECT          give a claim back
//!   need    SUBJECT SHAPE    "I need this entity to exist with a value of this shape"; the engine
//!                            marks it met the moment the world satisfies it
//!   done    SUBJECT          "this part is finished"
//!
//!   suggest SUBJECT BODY     "here is a next step worth taking", shown to the person next to that part
//!                            with the agent's cursor; BODY is {"text", "options": [{"label", "ask"}],
//!                            "input"?}: what to say, the one-click answers (each a full request the
//!                            person can send as it is), and a hint for what they might type instead
//!
//! A SUBJECT is "space" or "space/entity". Claims lapse after half an hour unless renewed.
use crate::{HUMAN, Store, sql};
use medium_kernel::{Reject, World, project, shape};
use rusqlite::params;
use serde_json::{Value as J, json};

pub const CLAIM_SECONDS: f64 = 1800.0;
pub const VERBS: &[&str] = &["claim", "release", "need", "done", "suggest"];

#[derive(Clone, Debug)]
pub struct Signal {
    pub id: i64,
    pub author: String,
    pub verb: String,
    pub space: String,
    pub entity: Option<String>,
    pub shape: Option<J>,
    pub status: String,
    pub age: f64,
}

impl Signal {
    pub fn subject(&self) -> String {
        match &self.entity {
            Some(e) => format!("{}/{e}", self.space),
            None => self.space.clone(),
        }
    }
    /// The compact form agents read: [id, verb, author, subject, status, shape?].
    pub fn to_json(&self) -> J {
        let mut v = vec![json!(self.id), json!(self.verb), json!(self.author), json!(self.subject()), json!(self.status)];
        if let Some(s) = &self.shape {
            v.push(s.clone());
        }
        J::Array(v)
    }
}

pub(crate) fn split(subject: &str) -> Result<(String, Option<String>), Reject> {
    let (space, entity) = match subject.split_once('/') {
        Some((s, e)) => (s, Some(e)),
        None => (subject, None),
    };
    if !medium_kernel::is_ident(space) || entity.is_some_and(|e| !medium_kernel::is_ident(e)) {
        return Err(Reject::new("malformed_request", format!("\"{subject}\" is not a subject")).hint("a subject is \"space\" or \"space/entity\""));
    }
    Ok((space.to_string(), entity.map(str::to_string)))
}

/// Is the entity `id` in `space` covered by a claim on `space`/`entity`: the space, the group, inside it?
pub(crate) fn covers(world: &World, space: &str, entity: Option<&str>, target_space: &str, target: &str) -> bool {
    if space != target_space {
        return false;
    }
    let Some(root) = entity else { return true };
    if target == root || target.starts_with(&format!("{root}.")) {
        return true;
    }
    let Ok(nodes) = world.space(space) else { return false };
    let (mut up, mut steps) = (nodes.get(target).and_then(|n| n["in"].as_str()), 0);
    while let Some(g) = up {
        if g == root {
            return true;
        }
        steps += 1;
        if steps > 64 {
            break;
        }
        up = nodes.get(g).and_then(|n| n["in"].as_str());
    }
    false
}

/// Is a need satisfied by this world? The entity exists, and its value fits the shape if one was given.
pub(crate) fn met(world: &World, s: &Signal) -> bool {
    let Ok(nodes) = world.space(&s.space) else { return false };
    let Some(id) = &s.entity else { return true };
    if !nodes.contains_key(id) {
        return false;
    }
    let Some(want) = &s.shape else { return true };
    let Ok(p) = project(nodes, &world.library, 0.0) else { return false };
    p.get(id, "value").is_some_and(|v| !v.is_fault() && shape::fits(v, want).is_ok())
}

/// The board as stored, read through any connection (including an open transaction).
pub(crate) fn signals_in(db: &rusqlite::Connection, open_only: bool) -> Vec<Signal> {
        let sql_text = "select id, author, verb, space, entity, shape, status, unixepoch('subsec') - at from signal order by id";
        let Ok(mut q) = db.prepare(sql_text) else { return vec![] };
        let rows = q.query_map([], |r| {
            let shape: Option<String> = r.get(5)?;
            Ok(Signal { id: r.get(0)?, author: r.get(1)?, verb: r.get(2)?, space: r.get(3)?, entity: r.get(4)?, shape: shape.and_then(|s| serde_json::from_str(&s).ok()), status: r.get(6)?, age: r.get(7)? })
        });
        let all: Vec<Signal> = rows.map(|r| r.flatten().collect()).unwrap_or_default();
        all.into_iter().filter(|s| !open_only || match s.verb.as_str() {
            "claim" => s.status == "held" && s.age < CLAIM_SECONDS,
            "need" | "suggest" => s.status == "open",
            _ => s.age < 600.0,
        }).collect()
}

/// A claim held by someone other than `author` that covers the entity.
pub(crate) fn blocking_claim(claims: &[Signal], world: &World, author: &str, space: &str, id: &str) -> Option<Signal> {
    claims.iter().find(|c| c.verb == "claim" && c.author != author && covers(world, &c.space, c.entity.as_deref(), space, id)).cloned()
}

/// Whether an input on a suggestion card takes a file (dropped, chosen or pasted as a path) as well as typed
/// text: the agent says so with `"file": true`, and an input that plainly asks for a file, a sheet or a
/// document counts without being told.
pub fn takes_file(field: &J) -> bool {
    if let Some(told) = field["file"].as_bool() {
        return told;
    }
    let words = format!("{} {}", field["label"].as_str().unwrap_or(""), field["hint"].as_str().unwrap_or("")).to_lowercase();
    ["file", "sheet", "csv", "xlsx", "excel", "document", "pdf", "export"].iter().any(|w| words.contains(w))
}

impl Store {
    pub fn signals(&self, open_only: bool) -> Vec<Signal> {
        signals_in(&self.db, open_only)
    }

    /// Posts a typed message. Returns its id, or refuses with a reason.
    pub fn tell(&mut self, author: &str, verb: &str, subject: &str, shape_arg: Option<&J>) -> Result<i64, Reject> {
        if !medium_kernel::is_ident(author) || author == HUMAN || author == crate::extra::DATA {
            return Err(Reject::new("malformed_request", "author must be your own short name, such as codex"));
        }
        if !VERBS.contains(&verb) {
            return Err(Reject::new("malformed_request", format!("\"{verb}\" is not a board verb")).hint(format!("verbs: {}", VERBS.join(", "))));
        }
        let (space, entity) = split(subject)?;
        if verb == "suggest" {
            return self.suggest(author, &space, entity.as_deref(), shape_arg.unwrap_or(&J::Null));
        }
        if let Some(s) = shape_arg {
            shape::check(s).map_err(|m| Reject::new("invalid_value", m))?;
        }
        if verb == "need" && entity.is_none() {
            return Err(Reject::new("malformed_request", "a need names an entity: \"space/entity\"").hint("add a shape to say what its value must look like"));
        }
        let world = self.read()?.1;
        match verb {
            "claim" => {
                // nobody else may already hold it, or anything inside it, or anything around it
                for c in self.signals(true).into_iter().filter(|c| c.verb == "claim" && c.author != author && c.space == space) {
                    let overlaps = match (&entity, &c.entity) {
                        (None, _) | (_, None) => true,
                        (Some(a), Some(b)) => covers(&world, &space, Some(b), &space, a) || covers(&world, &space, Some(a), &space, b),
                    };
                    if overlaps {
                        return Err(Reject::new("claimed", format!("{} already holds {}", c.author, c.subject())).hint("claim a different part, or post a need for what you want from it"));
                    }
                }
                // renewing your own claim replaces it
                self.db.execute("delete from signal where verb = 'claim' and author = ?1 and space = ?2 and entity is ?3", params![author, space, entity]).map_err(sql)?;
            }
            "release" => {
                self.db.execute("update signal set status = 'released' where verb = 'claim' and author = ?1 and space = ?2 and entity is ?3", params![author, space, entity]).map_err(sql)?;
            }
            _ => {}
        }
        let status = match verb {
            "claim" => "held",
            "need" if met(&world, &Signal { id: 0, author: author.into(), verb: verb.into(), space: space.clone(), entity: entity.clone(), shape: shape_arg.cloned(), status: String::new(), age: 0.0 }) => "met",
            "need" => "open",
            _ => "posted",
        };
        self.db.execute("insert into signal (at, author, verb, space, entity, shape, status) values (unixepoch('subsec'), ?1, ?2, ?3, ?4, ?5, ?6)",
            params![author, verb, space, entity, shape_arg.map(|s| s.to_string()), status]).map_err(sql)?;
        let id = self.db.last_insert_rowid();
        let line = match (verb, &shape_arg) {
            ("need", Some(s)) => format!("needs {subject} : {}", s),
            ("need", None) => format!("needs {subject}"),
            ("claim", _) => format!("claims {subject}"),
            ("release", _) => format!("releases {subject}"),
            _ => format!("finished {subject}"),
        };
        self.record(author, verb, &space, &format!("{line}{}", if status == "met" { " · already met" } else { "" }));
        Ok(id)
    }

    /// Posts a suggestion for the person: a next step, shown next to the part it is about. The body is
    /// trimmed to what the window shows: a sentence, at most three one-click answers, an optional hint.
    pub fn suggest(&mut self, author: &str, space: &str, entity: Option<&str>, body: &J) -> Result<i64, Reject> {
        let cut = |v: &J, n: usize| v.as_str().unwrap_or("").trim().chars().take(n).collect::<String>();
        let text = cut(&body["text"], 220);
        if text.is_empty() {
            return Err(Reject::new("malformed_request", "a suggestion needs a text").hint("{\"text\": \"…\", \"options\": [{\"label\": \"…\", \"ask\": \"the full request\"}], \"input\": \"…\"}"));
        }
        let options: Vec<J> = body["options"].as_array().into_iter().flatten().filter_map(|o| {
            let (label, ask) = (cut(&o["label"], 28), cut(&o["ask"], 600));
            (!label.is_empty() && !ask.is_empty()).then(|| json!({"label": label, "ask": ask}))
        }).take(3).collect();
        // what the agent needs from the person for this step, and where to find it: its own choice of inputs
        let steps: Vec<J> = body["steps"].as_array().into_iter().flatten().map(|t| cut(t, 110)).filter(|t| !t.is_empty()).take(4).map(J::from).collect();
        let fields: Vec<J> = body["fields"].as_array().into_iter().flatten().filter_map(|f| {
            let name: String = cut(&f["name"], 24).chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
            let label = cut(&f["label"], 32);
            let secret = f["secret"].as_bool().unwrap_or(false);
            (!name.is_empty() && !label.is_empty()).then(|| json!({"name": name, "label": label, "hint": cut(&f["hint"], 60), "secret": secret, "file": !secret && takes_file(f)}))
        }).take(3).collect();
        let kept = json!({"text": text, "options": options, "input": cut(&body["input"], 60), "steps": steps, "fields": fields});
        // the same thing is said once: a newer suggestion on the same part replaces the open one there
        self.db.execute("update signal set status = 'replaced' where verb = 'suggest' and status = 'open' and author = ?1 and space = ?2 and entity is ?3", params![author, space, entity]).map_err(sql)?;
        self.db.execute("insert into signal (at, author, verb, space, entity, shape, status) values (unixepoch('subsec'), ?1, 'suggest', ?2, ?3, ?4, 'open')", params![author, space, entity, kept.to_string()]).map_err(sql)?;
        let id = self.db.last_insert_rowid();
        self.record(author, "suggest", space, &format!("suggests: {text}"));
        Ok(id)
    }

    /// An author's open suggestions on a space are withdrawn, to make room for newer ones.
    pub fn retire_suggestions(&mut self, author: &str, space: &str) {
        let _ = self.db.execute("update signal set status = 'replaced' where verb = 'suggest' and status = 'open' and author = ?1 and space = ?2", params![author, space]);
    }

    /// The person answered a suggestion: "taken" or "dismissed". It is not shown again.
    pub fn close_suggestion(&mut self, id: i64, status: &str) {
        let _ = self.db.execute("update signal set status = ?2 where id = ?1 and verb = 'suggest'", params![id, status]);
    }

    /// Marks open needs that the world now satisfies, and says so in the activity stream.
    pub(crate) fn settle_needs(&mut self, world: &World, by: &str) {
        for s in self.signals(true).into_iter().filter(|s| s.verb == "need" && s.status == "open") {
            if met(world, &s) {
                let _ = self.db.execute("update signal set status = 'met' where id = ?1", params![s.id]);
                self.record(by, "met", &s.space, &format!("met {}'s need for {}", s.author, s.subject()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggestion_is_kept_trimmed_shown_once_and_closed_by_the_person() {
        let mut s = Store::memory(None).unwrap();
        let body = json!({"text": "Connect this chart to your real sales", "options": [{"label": "Use Supabase", "ask": "Connect the chart to Supabase"}, {"label": "", "ask": "dropped"}, {"label": "a", "ask": "b"}, {"label": "c", "ask": "d"}, {"label": "e", "ask": "f"}], "input": "Paste a URL"});
        let first = s.tell("guide", "suggest", "origin/title", Some(&body)).unwrap();
        let open: Vec<Signal> = s.signals(true).into_iter().filter(|x| x.verb == "suggest").collect();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].shape.as_ref().unwrap()["options"].as_array().unwrap().len(), 3);
        // said again on the same part, it replaces what was there
        let second = s.tell("guide", "suggest", "origin/title", Some(&body)).unwrap();
        assert_ne!(first, second);
        assert_eq!(s.signals(true).into_iter().filter(|x| x.verb == "suggest").count(), 1);
        s.close_suggestion(second, "dismissed");
        assert_eq!(s.signals(true).into_iter().filter(|x| x.verb == "suggest").count(), 0);
        assert!(s.tell("guide", "suggest", "origin/title", Some(&json!({"options": []}))).is_err());
    }
}

#[cfg(test)]
mod card_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn a_suggestion_keeps_the_steps_and_inputs_its_agent_chose() {
        let mut s = Store::memory(None).unwrap();
        s.commit(&json!({"base": 0, "author": "a", "ops": [{"op": "space", "space": "t"}]})).unwrap();
        s.suggest("guide", "t", None, &json!({"text": "Connect it", "steps": ["Open settings", ""], "fields": [{"name": "API Key!", "label": "Key", "secret": true}, {"label": "no name"}], "options": []})).unwrap();
        let kept = s.signals(true).into_iter().find(|x| x.verb == "suggest").unwrap().shape.unwrap();
        assert_eq!(kept["steps"], json!(["Open settings"]));
        assert_eq!(kept["fields"], json!([{"name": "api_key_", "label": "Key", "hint": "", "secret": true, "file": false}]));
    }
}
