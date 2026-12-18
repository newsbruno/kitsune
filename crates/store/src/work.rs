//! Work handed to AI harnesses by workers, and live values.
//!
//! A worker is an entity; running it raises its request number (see the kernel). Everything about
//! doing the work lives here, beside the world: which requests were taken (`job`), which workers the
//! person allowed to run (`allow`), and progress while a job runs (`live`). Live values are laid over
//! the world when a viewer reads it and are never part of history; only a job's final answer is
//! committed, as one ordinary revision.
use crate::{Store, sql};
use medium_kernel::{Reject, World};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value as J, json};

/// One worker found in the world.
#[derive(Clone, Debug)]
pub struct WorkerRef {
    pub space: String,
    pub id: String,
    pub node: J,
    /// The newest request: (number, prompt).
    pub request: (i64, String),
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct Allowance {
    pub harness: String,
    pub mode: String,
    pub target: String,
    pub allowed: bool,
}

impl Store {
    pub(crate) fn init_work(&self) -> Result<(), Reject> {
        self.db.execute_batch(
            "create table if not exists live (space text not null, id text not null, value text not null, at real not null, primary key (space, id));
             create table if not exists allow (space text not null, worker text not null, harness text not null, mode text not null, target text not null, allowed integer not null, at real not null, primary key (space, worker));
             create table if not exists thread (space text not null, worker text not null, harness text not null, session text not null, at real not null, primary key (space, worker));
             create table if not exists trigger (space text not null, worker text not null, at real not null, seen text not null, busy integer not null default 0, primary key (space, worker));
             create table if not exists job (id integer primary key, space text not null, worker text not null, seq integer not null, prompt text not null, status text not null, started real not null default (unixepoch('subsec')), ended real, log text not null default '');",
        ).map_err(sql)
    }

    // ---- live values ----

    /// Sets the value an entity shows while work is under way, without committing.
    pub fn set_live(&mut self, space: &str, id: &str, value: &J) {
        let _ = self.db.execute("insert into live values (?1, ?2, ?3, unixepoch('subsec')) on conflict(space,id) do update set value=excluded.value, at=excluded.at where live.value<>excluded.value", params![space, id, value.to_string()]);
    }
    /// Removes live values: one entity, or with `id` ending in '.', every member of that name.
    pub fn clear_live(&mut self, space: &str, id: &str) {
        let _ = if let Some(prefix) = id.strip_suffix('.') {
            self.db.execute("delete from live where space = ?1 and substr(id, 1, ?3) = ?2", params![space, format!("{prefix}."), prefix.len() as i64 + 1])
        } else {
            self.db.execute("delete from live where space = ?1 and id = ?2", params![space, id])
        };
    }
    pub fn clear_live_space(&mut self, space: &str) {
        let _ = self.db.execute("delete from live where space = ?1", params![space]);
    }
    /// Changes whenever a live value is set or cleared.
    pub fn live_stamp(&self) -> (i64, f64) {
        self.db.query_row("select count(*), coalesce(max(at), 0) from live", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or((0, 0.0))
    }
    pub fn live(&self) -> Vec<(String, String, J)> {
        let Ok(mut q) = self.db.prepare("select space, id, value from live") else { return vec![] };
        q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .map(|rows| rows.flatten().filter_map(|(s, i, v)| serde_json::from_str(&v).ok().map(|v| (s, i, v))).collect())
            .unwrap_or_default()
    }
    /// The world as a person should see it now: the stored world with live values laid over it.
    pub fn read_live(&self) -> Result<(i64, World), Reject> {
        let (rev, mut w) = self.read_projected()?;
        overlay(&mut w, &self.live());
        self.own_view(&mut w);
        Ok((rev, w))
    }

    // ---- permission ----

    pub fn allowance(&self, space: &str, worker: &str) -> Option<Allowance> {
        self.db.query_row("select harness, mode, target, allowed from allow where space = ?1 and worker = ?2", params![space, worker], |r| {
            Ok(Allowance { harness: r.get(0)?, mode: r.get(1)?, target: r.get(2)?, allowed: r.get::<_, i64>(3)? != 0 })
        }).optional().ok().flatten()
    }
    /// Records the person's decision for a worker as it is now configured. Changing its harness, mode or
    /// target later asks again.
    pub fn decide_worker(&mut self, space: &str, worker: &str, harness: &str, mode: &str, target: &str, allowed: bool) -> Result<(), Reject> {
        self.db.execute("insert or replace into allow values (?1, ?2, ?3, ?4, ?5, ?6, unixepoch('subsec'))", params![space, worker, harness, mode, target, allowed as i64]).map_err(sql)?;
        Ok(())
    }

    // ---- conversations that continue across runs ----

    /// The harness session a worker continues, if it keeps one with this harness.
    pub fn thread_of(&self, space: &str, worker: &str, harness: &str) -> Option<String> {
        self.db.query_row("select session from thread where space = ?1 and worker = ?2 and harness = ?3", params![space, worker, harness], |r| r.get(0)).optional().ok().flatten()
    }
    pub fn set_thread(&mut self, space: &str, worker: &str, harness: &str, session: &str) {
        let _ = self.db.execute("insert or replace into thread values (?1, ?2, ?3, ?4, unixepoch('subsec'))", params![space, worker, harness, session]);
    }
    pub fn forget_thread(&mut self, space: &str, worker: &str) {
        let _ = self.db.execute("delete from thread where space = ?1 and worker = ?2", params![space, worker]);
    }

    // ---- jobs ----

    /// The highest request number already taken for this worker.
    pub fn taken(&self, space: &str, worker: &str) -> i64 {
        self.db.query_row("select coalesce(max(seq), 0) from job where space = ?1 and worker = ?2", params![space, worker], |r| r.get(0)).unwrap_or(0)
    }
    pub fn take_job(&mut self, space: &str, worker: &str, seq: i64, prompt: &str, status: &str, log: &str) -> Result<i64, Reject> {
        self.db.execute("insert into job (space, worker, seq, prompt, status, log) values (?1, ?2, ?3, ?4, ?5, ?6)", params![space, worker, seq, prompt, status, log]).map_err(sql)?;
        Ok(self.db.last_insert_rowid())
    }
    pub fn end_job(&mut self, job: i64, status: &str) {
        let _ = self.db.execute("update job set status = ?2, ended = unixepoch('subsec') where id = ?1", params![job, status]);
    }
    /// Jobs started but not ended: (job, space, worker). After a crash these are stale.
    pub fn open_jobs(&self) -> Vec<(i64, String, String)> {
        let Ok(mut q) = self.db.prepare("select id, space, worker from job where ended is null") else { return vec![] };
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }
}

/// Every worker in the world with its newest request.
pub fn workers(w: &World) -> Vec<WorkerRef> {
    let mut out = vec![];
    for (space, nodes) in &w.spaces {
        let Some(nodes) = nodes.as_object() else { continue };
        for (id, node) in nodes {
            if node["kind"] != "worker" {
                continue;
            }
            let member = |m: &str| nodes.get(&format!("{id}.{m}")).map(|n| n["value"].clone()).unwrap_or(J::Null);
            let req = member("request");
            let seq = req.get(1).and_then(J::as_f64).unwrap_or(0.0) as i64;
            let prompt = req.get(2).and_then(J::as_str).unwrap_or("").to_string();
            out.push(WorkerRef { space: space.clone(), id: id.clone(), node: node.clone(), request: (seq, prompt), status: member("status").as_str().unwrap_or("idle").to_string() });
        }
    }
    out
}

/// Lays live values over a world: each replaces the `value` of an entity that exists.
pub fn overlay(w: &mut World, live: &[(String, String, J)]) {
    for (space, id, v) in live {
        if let Some(n) = w.spaces.get_mut(space).and_then(|s| s.get_mut(id)).and_then(J::as_object_mut) {
            if n.contains_key("value") {
                n.insert("value".into(), v.clone());
            }
        }
    }
}

/// A JSON value as the literal expression a state holds: arrays become ["list", ...].
pub fn as_literal(v: &J) -> J {
    match v {
        J::Array(a) => J::Array(std::iter::once(J::from("list")).chain(a.iter().map(as_literal)).collect()),
        J::Null => J::from(""),
        other => other.clone(),
    }
}

/// How a worker is set up now, with expressions evaluated and `any` harness resolved.
#[derive(Clone, Debug)]
pub struct Config {
    pub harness: String,
    pub mode: String,
    pub target: String,
    pub brief: String,
    pub timeout: f64,
    pub into: Option<String>,
    pub returns: J,
    pub append: bool,
    /// For a folder worker: the absolute folder it works in, with ~ expanded.
    pub folder: String,
    pub keep_thread: bool,
}

pub fn config(w: &World, wr: &WorkerRef) -> Config {
    let node = &wr.node;
    // a field written out in plain words is read as it stands; working out the whole space is only for one that is an
    // expression (this is asked every second or so, for every worker that waits)
    let projected = std::cell::OnceCell::new();
    let field = |k: &str| -> Option<String> {
        let literal = node.get(k);
        if literal.is_none_or(|v| v.is_string() || v.is_null()) {
            return literal.and_then(J::as_str).map(str::to_string);
        }
        projected.get_or_init(|| w.space(&wr.space).ok().and_then(|n| medium_kernel::project(n, &w.library, 0.0).ok()))
            .as_ref().and_then(|p| p.get(&wr.id, k)).map(|v| v.text())
    };
    let harness = match field("harness").as_deref() {
        Some(h @ ("codex" | "claude")) => h.to_string(),
        _ => crate::extra::which_agent().unwrap_or_else(|| "codex".into()),
    };
    let mode = field("mode").filter(|m| m == "build" || m == "folder").unwrap_or_else(|| "answer".into());
    let folder = field("folder").map(|f| match f.strip_prefix('~') {
        Some(rest) => format!("{}{rest}", std::env::var("HOME").unwrap_or_default()),
        None => f,
    }).map(|f| f.trim_end_matches('/').to_string()).unwrap_or_default();
    Config {
        harness,
        // what the person allows: the space a builder writes, or the folder a folder worker works in
        target: if mode == "folder" { folder.clone() } else { field("target").unwrap_or_default() },
        mode,
        folder,
        keep_thread: field("thread").as_deref() == Some("keep"),
        brief: field("brief").unwrap_or_default(),
        timeout: field("timeout").and_then(|t| t.parse().ok()).unwrap_or(600.0),
        into: node.get("into").and_then(J::as_str).map(str::to_string),
        returns: node.get("returns").cloned().unwrap_or_else(|| J::from("text")),
        append: node.get("append") == Some(&J::Bool(true)),
    }
}

/// A worker that starts itself: how often, on what change, and what it is asked.
pub struct Standing {
    pub space: String,
    pub id: String,
    pub label: String,
    pub every: Option<f64>,
    pub when: Option<String>,
    pub task: String,
    pub status: String,
    pub output: String,
    /// Seconds until its next timed run, when it has one.
    pub next_in: Option<f64>,
}

fn standing_of(wr: &WorkerRef) -> Option<(Option<f64>, Option<String>, String)> {
    let every = wr.node["every"].as_f64().filter(|e| *e > 0.0).map(|e| e.max(60.0));
    let when = wr.node["when"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    if every.is_none() && when.is_none() {
        return None;
    }
    let task = wr.node["task"].as_str().filter(|t| !t.trim().is_empty()).unwrap_or("Do your job now, on what is in the application as it stands.").to_string();
    Some((every, when, task))
}

impl Store {
    /// The staff: every worker that starts itself, with what it last did and when it runs next.
    pub fn staff(&self) -> Vec<Standing> {
        let Ok((_, w)) = self.read_live() else { return vec![] };
        self.staff_in(&w)
    }

    /// The viewer has already loaded the current revision and live overlay.
    pub fn staff_in(&self,w:&World)->Vec<Standing>{
        let now: f64 = self.db.query_row("select unixepoch('subsec')", [], |r| r.get(0)).unwrap_or(0.0);
        workers(w).into_iter().filter_map(|wr| {
            let (every, when, task) = standing_of(&wr)?;
            let last: Option<f64> = self.db.query_row("select at from trigger where space = ?1 and worker = ?2", params![wr.space, wr.id], |r| r.get(0)).ok();
            let output = w.space(&wr.space).ok().and_then(|n| n.get(&format!("{}.output", wr.id))).and_then(|n| n["value"].as_str()).unwrap_or("").to_string();
            Some(Standing { label: wr.node["label"].as_str().unwrap_or(&wr.id).to_string(), next_in: every.map(|e| (last.unwrap_or(now) + e - now).max(0.0)), space: wr.space, id: wr.id, every, when, task, status: wr.status, output })
        }).collect()
    }

    /// Starts the workers whose time has come or whose state has changed, as a person pressing their
    /// button would: a request is written, and the runner takes it (the first run still waits to be allowed).
    /// A worker already at work is left alone, and what changes while it works does not start it again, so a
    /// worker that writes into the state it watches does not run for ever. Returns who was started.
    pub fn fire_triggers(&mut self) -> Result<Vec<(String, String)>, Reject> {
        let (rev, w) = self.read_live()?;
        let now: f64 = self.db.query_row("select unixepoch('subsec')", [], |r| r.get(0)).map_err(sql)?;
        let mut ops = vec![];
        let mut fired = vec![];
        for wr in workers(&w) {
            let Some((every, when, task)) = standing_of(&wr) else { continue };
            let watched = when.as_ref().and_then(|s| w.space(&wr.space).ok().and_then(|n| n.get(s)).map(|n| n["value"].to_string())).unwrap_or_default();
            let row: Option<(f64, String, i64)> = self.db.query_row("select at, seen, busy from trigger where space = ?1 and worker = ?2", params![wr.space, wr.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok();
            let working = matches!(wr.status.as_str(), "running" | "queued" | "waiting" | "stopping") || wr.request.0 > self.taken(&wr.space, &wr.id);
            let put = |at: f64, busy: bool| { let _ = self.db.execute("insert or replace into trigger values (?1, ?2, ?3, ?4, ?5)", params![wr.space, wr.id, at, watched, busy as i64]); };
            match row {
                // first seen: the clock starts now and the state as it stands is the baseline
                None => put(now, working),
                Some((at, _, _)) if working => put(at, true),
                // it has just finished: what it wrote itself is not news
                Some((at, _, 1)) => put(at, false),
                Some((at, seen, _)) => {
                    let due = every.is_some_and(|e| now - at >= e);
                    let changed = when.is_some() && seen != watched && now - at >= 20.0;
                    if due || changed {
                        ops.push(json!({"op": "patch", "space": wr.space, "id": format!("{}.request", wr.id), "fields": {"value": ["list", wr.request.0 + 1, task]}}));
                        fired.push((wr.space.clone(), wr.id.clone()));
                        put(now, true);
                    } else if when.is_some() && seen != watched {
                        // changed too soon after its last run: looked at again next time
                    }
                }
            }
        }
        if !ops.is_empty() {
            self.commit(&json!({"base": rev, "author": "engine", "note": "staff started by their schedule or by a change", "ops": ops}))?;
        }
        Ok(fired)
    }
}

/// Workers with a request nobody has taken yet, each with whether the person has allowed it as it is now
/// set up: Some(true) allowed, Some(false) refused, None not decided.
pub fn pending(store: &Store, w: &World) -> Vec<(WorkerRef, Config, Option<bool>)> {
    workers(w).into_iter().filter(|wr| wr.request.0 > store.taken(&wr.space, &wr.id) && wr.status != "stopping").map(|wr| {
        let c = config(w, &wr);
        // a folder worker with no folder has nothing to allow: the runner tells it to choose one
        let decided = if c.mode == "folder" && c.folder.is_empty() { Some(true) } else { store.allowance(&wr.space, &wr.id).filter(|a| a.harness == c.harness && a.mode == c.mode && a.target == c.target).map(|a| a.allowed) };
        (wr, c, decided)
    }).collect()
}

/// A shape as a JSON schema strict enough for Codex's structured output.
pub fn schema_of(shape: &J) -> J {
    match shape {
        J::String(t) => match t.as_str() {
            "number" => json!({"type": "number"}),
            "bool" => json!({"type": "boolean"}),
            _ => json!({"type": "string"}),
        },
        J::Array(a) => match a.first().and_then(J::as_str) {
            Some("list") => json!({"type": "array", "items": schema_of(a.get(1).unwrap_or(&J::Null))}),
            Some("row") => {
                let names: Vec<&str> = a[1..].iter().filter_map(|f| f[0].as_str()).collect();
                let props: serde_json::Map<String, J> = a[1..].iter().filter_map(|f| Some((f[0].as_str()?.to_string(), schema_of(&f[1])))).collect();
                json!({"type": "object", "additionalProperties": false, "required": names, "properties": props})
            }
            Some("one") => json!({"type": "string", "enum": a[1..].to_vec()}),
            _ => json!({"type": "string"}),
        },
        _ => json!({"type": "string"}),
    }
}
