//! One SQLite file is the rendezvous for every client: viewer, CLI, agents.
//!
//!   log(rev, author, note, ops, at)   every committed batch, forever
//!   snapshot(rev, world)              the world at some revisions, so any revision can be rebuilt by replay
//!   head(rev, world)                  the current world, for cheap reads
//!   presence(author, ...)             where each participant last acted and what they say they are doing; not history
//!   proposal(id, ...)                 batches waiting for a person to accept or reject
//!   policy(space, mode)               spaces where non-human authors may only propose
use medium_kernel::{FaultNote, Reject, World, apply_batch, project};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value as J, json};
use std::path::Path;

pub const SNAPSHOT_EVERY: i64 = 32;
pub const MAX_WORLD_BYTES: usize = 32 * 1024 * 1024;
/// The author name the viewer commits under. Only this author bypasses `ask` policies.
pub const HUMAN: &str = "human";

mod adapt;
mod opportunities;
pub mod board;
pub mod build_feed;
pub mod extra;
mod documents;
pub mod table;
pub mod stream;
pub mod links;
pub mod insights;
pub mod learn;
pub mod people;
pub mod records;
pub mod work;
pub mod scheduler;

pub struct Store {
    pub(crate) db: Connection,
    /// The member this connection acts as, when it is not the one seated at the machine's own window: a
    /// browser that came in by an invite link, or a window started with MEDIUM_SEAT.
    pub(crate) acting: Option<String>,
    /// Whether what this connection's member chooses and types on a screen is kept as their own view
    /// (see `people::Store::commit_own`) instead of being written into the world for everyone.
    pub(crate) own: bool,
    /// The world as this connection last read or wrote it, by revision.
    seen: std::cell::RefCell<Option<Seen>>,
}

/// A revision of the world as already read, with the text of each of its parts as written: a change writes out only
/// the spaces it touched, and nobody reads again what has not moved.
struct Seen {
    rev: i64,
    world: World,
    library: (std::sync::Arc<serde_json::Map<String, J>>, String),
    spaces: std::collections::HashMap<String, (std::sync::Arc<J>, String)>,
}
impl Seen {
    fn empty() -> Seen {
        Seen { rev: -1, world: World::empty(), library: Default::default(), spaces: Default::default() }
    }
    /// The world as the file holds it: the text `World::to_json` gives.
    fn write(&mut self, world: &World) -> String {
        use std::sync::Arc;
        if self.library.1.is_empty() || !Arc::ptr_eq(&self.library.0, &world.library) {
            self.library = (world.library.clone(), serde_json::to_string(&*world.library).unwrap_or_default());
        }
        self.spaces.retain(|k, _| world.spaces.contains_key(k));
        for (name, held) in world.spaces.iter_held() {
            if !self.spaces.get(name).is_some_and(|s| Arc::ptr_eq(&s.0, held)) {
                self.spaces.insert(name.clone(), (held.clone(), serde_json::to_string(&**held).unwrap_or_default()));
            }
        }
        let mut out = String::with_capacity(self.library.1.len() + self.spaces.values().map(|s| s.1.len() + 72).sum::<usize>() + 64);
        out.push_str("{\"version\":1,\"spaces\":{");
        for (i, name) in world.spaces.keys().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&J::from(name.as_str()).to_string());
            out.push(':');
            out.push_str(&self.spaces[name].1);
        }
        out.push_str("},\"library\":");
        out.push_str(&self.library.1);
        out.push('}');
        out
    }
}
/// The current world, read from the file only when this connection has not seen its revision.
fn current(db: &Connection, seen: &std::cell::RefCell<Option<Seen>>) -> Result<(i64, World), Reject> {
    let rev: i64 = db.prepare_cached("select rev from head").and_then(|mut q| q.query_row([], |r| r.get(0))).map_err(sql)?;
    if let Some(s) = seen.borrow().as_ref().filter(|s| s.rev == rev) {
        return Ok((rev, s.world.clone()));
    }
    // both from one look at the file: another client may write between two
    let (rev, text): (i64, String) = db.query_row("select rev, world from head", [], |r| Ok((r.get(0)?, r.get(1)?))).map_err(sql)?;
    let world = parse(&text)?;
    let mut s = seen.borrow_mut();
    let s = s.get_or_insert_with(Seen::empty);
    (s.rev, s.world) = (rev, world.clone());
    Ok((rev, world))
}

#[derive(Debug)]
pub struct Committed {
    pub revision: i64,
    pub faults: Vec<FaultNote>,
    /// How many newer revisions this batch was replayed on top of.
    pub rebased: i64,
    /// Set when the batch was held for approval instead of applied.
    pub proposal: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Presence {
    pub author: String,
    pub space: String,
    pub x: f64,
    pub y: f64,
    pub intent: String,
    pub age_seconds: f64,
}

#[derive(Clone, Debug)]
pub struct Proposal {
    pub id: i64,
    pub author: String,
    pub note: String,
    pub ops: Vec<J>,
    pub status: String,
}

pub(crate) fn sql(e: rusqlite::Error) -> Reject {
    Reject::new("storage", e.to_string())
}

/// The entity an operation writes, if it is an entity-level write.
fn target(op: &J) -> Option<(String, String)> {
    match op["op"].as_str()? {
        "create" | "patch" | "delete" => Some((op["space"].as_str()?.to_string(), op["id"].as_str()?.to_string())),
        "use" => Some((op["space"].as_str()?.to_string(), op["id"].as_str()?.to_string())),
        _ => None,
    }
}

fn note_for(ops: &[J]) -> String {
    let one = |o: &J| ["op", "space", "id", "name", "revision"].iter().filter_map(|k| o.get(*k)).map(|v| v.as_str().map_or(v.to_string(), str::to_string)).collect::<Vec<_>>().join(" ");
    let mut s = ops.iter().take(3).map(one).collect::<Vec<_>>().join(", ");
    if ops.len() > 3 {
        s += &format!(" and {} more", ops.len() - 3);
    }
    s
}

impl Store {
    /// Opens or creates a world file. A new file starts from `seed`, or from an empty world.
    pub fn open(path: &Path, seed: Option<&str>) -> Result<Store, Reject> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Reject::new("storage", e.to_string()))?;
        }
        let db = Connection::open(path).map_err(sql)?;
        // with a write-ahead log nobody reading waits for somebody writing, so the window stays smooth while agents
        // save. If another program is in the middle of a change the file stays as it is until the next opening.
        let _ = db.busy_timeout(std::time::Duration::from_millis(250));
        let _ = db.query_row("pragma journal_mode = wal", [], |r| r.get::<_, String>(0));
        let _ = db.execute_batch("pragma synchronous = normal");
        Store::init(db, seed)
    }
    /// For a connection that must never be held up: folding the write-ahead log back into the file is left to
    /// another connection (see `fold`), unless it is never done.
    pub fn folds_elsewhere(&self) {
        let _ = self.db.execute_batch("pragma wal_autocheckpoint = 20000");
    }
    /// Folds the write-ahead log back into the file, as far as can be done without making anybody wait.
    pub fn fold(&self) {
        let _ = self.db.query_row("pragma wal_checkpoint(passive)", [], |_| Ok(()));
    }
    pub fn memory(seed: Option<&str>) -> Result<Store, Reject> {
        Store::init(Connection::open_in_memory().map_err(sql)?, seed)
    }
    fn init(db: Connection, seed: Option<&str>) -> Result<Store, Reject> {
        db.busy_timeout(std::time::Duration::from_secs(3)).map_err(sql)?;
        db.execute_batch(
            "create table if not exists log (rev integer primary key, author text not null, note text not null, ops text not null, at text not null default (datetime('now')));
             create table if not exists snapshot (rev integer primary key, world text not null);
             create table if not exists head (id integer primary key check (id = 0), rev integer not null, world text not null);
             create table if not exists presence (author text primary key, space text not null, x real not null, y real not null, intent text not null, at real not null);
             create table if not exists proposal (id integer primary key, author text not null, note text not null, ops text not null, status text not null default 'pending', at text not null default (datetime('now')));
             create table if not exists adaptation (proposal_id integer primary key, base integer not null, previous_text text not null, reversal_of integer);
             create table if not exists policy (space text primary key, mode text not null);
             create table if not exists build_feed (ask integer, space text, anchor text, author text, title text, status text, detail text, at real, primary key(ask,anchor));
             create table if not exists activity (id integer primary key, at real not null, author text not null, kind text not null, space text not null, text text not null);
             create table if not exists port (name text primary key, path text not null);
             create table if not exists picture (name text primary key, path text not null, png blob not null, w integer not null, h integer not null);
             create table if not exists signal (id integer primary key, at real not null, author text not null, verb text not null, space text not null, entity text, shape text, status text not null);
             create table if not exists ask (id integer primary key, space text not null, text text not null, status text not null default 'waiting', agent text not null default '', at text not null default (datetime('now')));",
        )
        .map_err(sql)?;
        let mut s = Store { db, acting: std::env::var("MEDIUM_SEAT").ok().filter(|m| !m.is_empty()), own: false, seen: Default::default() };
        s.init_work()?;
        s.init_people()?;
        s.init_records()?;
        if s.db.query_row("select 1 from head", [], |_| Ok(())).optional().map_err(sql)?.is_none() {
            let world = match seed {
                Some(text) => World::from_json(serde_json::from_str(text).map_err(|e| Reject::new("unsupported_world", e.to_string()))?)?,
                None => World::empty(),
            };
            world.validate()?;
            let text = world.to_json().to_string();
            let tx = s.db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sql)?;
            // another client may have seeded between our check and this lock
            if tx.query_row("select 1 from head", [], |_| Ok(())).optional().map_err(sql)?.is_none() {
                tx.execute("insert into log (rev, author, note, ops) values (0, 'engine', 'First light', '[]')", []).map_err(sql)?;
                tx.execute("insert into snapshot values (0, ?1)", params![text]).map_err(sql)?;
                tx.execute("insert into head values (0, 0, ?1)", params![text]).map_err(sql)?;
            }
            tx.commit().map_err(sql)?;
        }
        Ok(s)
    }

    pub fn head(&self) -> Result<i64, Reject> {
        self.db.query_row("select rev from head", [], |r| r.get(0)).map_err(sql)
    }
    /// Changes whenever any client writes anything to the file. Cheap enough to poll every frame.
    pub fn data_version(&self) -> i64 {
        self.db.query_row("pragma data_version", [], |r| r.get(0)).unwrap_or(0)
    }
pub fn rev(&self) -> i64 {
        self.db.query_row("select rev from head", [], |r| r.get(0)).unwrap_or(-1)
    }
        pub fn read(&self) -> Result<(i64, World), Reject> {
        current(&self.db, &self.seen)
    }
    /// (revision, author, note, timestamp), newest first.
    pub fn history(&self, limit: i64) -> Result<Vec<(i64, String, String, String)>, Reject> {
        let mut q = self.db.prepare("select rev, author, note, at from log order by rev desc limit ?1").map_err(sql)?;
        let rows = q.query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(sql)?;
        rows.collect::<Result<_, _>>().map_err(sql)
    }
    /// Rebuilds the world as it was at `rev` from the nearest snapshot and the log.
    pub fn world_at(&self, rev: i64) -> Result<World, Reject> {
        world_at(&self.db, rev)
    }

    /// Commits `{"base": n, "author": "...", "ops": [...]}` atomically.
    ///
    /// A batch based on an older revision is replayed on the current one when nobody else wrote
    /// the same entities in between; clicks (`activate`) always replay. With `"propose": true`, or
    /// when a touched space has the `ask` policy and the author is not the person, the batch is
    /// validated and held as a proposal instead.
    pub fn commit(&mut self, request: &J) -> Result<Committed, Reject> {
        if request["author"] == extra::DATA {
            return Err(Reject::new("malformed_request", "\"data\" is reserved for granted data sources"));
        }
        // the person at the window acts as the seated member: a viewer uses applications (a press, or a value
        // typed, switched or chosen) and does not alter how they are made, and what a member does in an
        // application is credited to them
        let person = request["author"] == HUMAN;
        let ops = request["ops"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let using = |o: &J| o["op"] == "activate" || (o["op"] == "patch" && o["fields"].as_object().is_some_and(|f| f.len() == 1 && f.contains_key("value")));
        if person && !ops.iter().all(using) {
            self.may("change")?;
        }
        let done = if person && self.own && self.seat().is_some() { self.commit_own(request)? } else { self.commit_as(request, false)? };
        if person && done.proposal.is_none() {
            if let Some(space) = ops.iter().find_map(|o| o["space"].as_str()) {
                self.credit(space, "act");
            }
        }
        Ok(done)
    }

    /// `trusted` is for writes the person has already authorised by other means (a granted data source).
    pub(crate) fn commit_as(&mut self, request: &J, trusted: bool) -> Result<Committed, Reject> {
        self.commit_checked(request, trusted, |_,_,_| Ok(()))
    }

    fn commit_checked(&mut self, request: &J, trusted: bool,
        check: impl FnOnce(&Connection, i64, &World) -> Result<(), Reject>) -> Result<Committed, Reject> {
        let started = std::time::Instant::now();
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(sql)?;
        let (rev, world) = current(&tx, &self.seen)?;
        let base = request.get("base").and_then(J::as_i64).ok_or_else(|| Reject::new("malformed_request", "base must be the integer revision you last observed"))?;
        if base > rev || base < 0 {
            return Err(Reject::new("malformed_request", format!("base {base} is not a revision; the world is at {rev}")));
        }
        let author = request.get("author").and_then(J::as_str).filter(|a| medium_kernel::is_ident(a)).ok_or_else(|| Reject::new("malformed_request", "author must be a short identifier such as \"claude\""))?;
        let ops = request.get("ops").and_then(J::as_array).ok_or_else(|| Reject::new("malformed_request", "ops must be a list of operations"))?;
        let restoring = ops.iter().any(|o| o["op"] == "restore");
        if restoring && ops.len() != 1 {
            return Err(Reject::new("malformed_operation", "restore must be the only operation in its batch"));
        }
        if base < rev {
            if restoring {
                return Err(Reject::new("conflict", format!("the world moved from revision {base} to {rev}; look again before restoring")));
            }
            let mine: Vec<(String, String)> = ops.iter().filter_map(target).collect();
            let mut q = tx.prepare("select rev, author, ops from log where rev > ?1 order by rev").map_err(sql)?;
            let between: Vec<(i64, String, String)> = q.query_map(params![base], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)?;
            drop(q);
            for (r, who, theirs) in between {
                let theirs: Vec<J> = serde_json::from_str(&theirs).unwrap_or_default();
                if theirs.iter().any(|o| o["op"] == "restore") {
                    return Err(Reject::new("conflict", format!("revision {r} by {who} restored an earlier world")).hint("look again, then resubmit with the current revision as base"));
                }
                if let Some((space, id)) = theirs.iter().filter_map(target).find(|t| mine.contains(t)) {
                    return Err(Reject::new("conflict", format!("{who} changed {space}/{id} in revision {r}, after the revision {base} you based this on")).at(format!("{space}/{id}")).hint("look at that entity, then resubmit with the current revision as base"));
                }
            }
        }
        check(&tx, rev, &world)?;
        let (next, faults) = if restoring {
            let target = ops[0].get("revision").and_then(J::as_i64).ok_or_else(|| Reject::new("malformed_operation", "restore needs an integer revision"))?;
            let w = world_at(&tx, target)?;
            let faults = w.validate()?;
            (w, faults)
        } else {
            apply_batch(&world, ops)?
        };
        // contracts: a batch may not leave a declared shape broken that was intact before.
        // Granted data is let through, and shows the break as a fault instead.
        if !trusted && faults.iter().any(|f| f.message.starts_with(medium_kernel::CONTRACT)) {
            let before = world.validate().unwrap_or_default();
            if let Some(f) = faults.iter().find(|f| f.message.starts_with(medium_kernel::CONTRACT) && !before.iter().any(|b| b.at == f.at)) {
                return Err(Reject::new("contract", format!("{} {}", f.at, f.message)).at(f.at.clone()).hint("the value must keep the shape declared on that entity; change the value, or change the shape on purpose"));
            }
        }
        // claims: another agent's claimed part is off limits. The person and granted data are never held back.
        if author != HUMAN && author != extra::DATA {
            // Preserve a live company binding across AI edits. Replacements need
            // an explicit human change instead of silently detaching the data.
            for (space,nodes) in &world.spaces{
                for (id,n) in nodes.as_object().into_iter().flatten(){
                    if n["kind"]!="state" || !n["source"].as_str().is_some_and(|s|s.starts_with("records.kit_")){continue}
                    let after=&next.spaces.get(space).and_then(|s|s.get(id));
                    if !after.is_some_and(|v|v["kind"]=="state" && v["source"]==n["source"] && v["value"]==n["value"]){
                        return Err(Reject::new("live_binding",format!("Keep {space}/{id} connected to its Company view. Edit the display or propose a record change.")));
                    }
                }
            }
            let claims = board::signals_in(&tx, true);
            for (space, id) in ops.iter().filter_map(target) {
                if let Some(c) = board::blocking_claim(&claims, &next, author, &space, &id).or_else(|| board::blocking_claim(&claims, &world, author, &space, &id)) {
                    return Err(Reject::new("claimed", format!("{} holds {}, which includes {space}/{id}", c.author, c.subject())).at(format!("{space}/{id}")).hint("work outside it, or post a need on the board saying what you want from it"));
                }
            }
        }
        let mut write = self.seen.borrow_mut();
        let seen = write.get_or_insert_with(Seen::empty);
        let out = seen.write(&next);
        if out.len() > MAX_WORLD_BYTES {
            return Err(Reject::new("limit", format!("the world would exceed {} MB", MAX_WORLD_BYTES / 1048576)));
        }
        // a short note of what the change is for, when the author gives one; otherwise what it touches
        let note = request["note"].as_str().filter(|n| !n.trim().is_empty()).map(|n| n.chars().take(200).collect()).unwrap_or_else(|| note_for(ops));
        let ops_text = J::Array(ops.clone()).to_string();

        // approval: explicit, or required by policy
        let mut hold = request["propose"] == true;
        if author != HUMAN && !hold && !trusted {
            let mut q = tx.prepare("select space from policy where mode = 'ask'").map_err(sql)?;
            let asks: Vec<String> = q.query_map([], |r| r.get(0)).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)?;
            hold = restoring && !asks.is_empty() || ops.iter().any(|o| o["space"].as_str().is_some_and(|s| asks.iter().any(|a| a == s)));
        }
        if hold {
            tx.execute("insert into proposal (author, note, ops) values (?1, ?2, ?3)", params![author, note, ops_text]).map_err(sql)?;
            let id = tx.last_insert_rowid();
            touch(&tx, author, ops, &next, "waiting for approval")?;
            tx.commit().map_err(sql)?;
            return Ok(Committed { revision: rev, faults, rebased: rev - base, proposal: Some(id) });
        }

        let new = rev + 1;
        tx.execute("insert into log (rev, author, note, ops) values (?1, ?2, ?3, ?4)", params![new, author, note, ops_text]).map_err(sql)?;
        // a restore is not replayable from ops alone, so it always leaves a snapshot
        if restoring || new % SNAPSHOT_EVERY == 0 {
            tx.execute("insert into snapshot values (?1, ?2)", params![new, out]).map_err(sql)?;
        }
        tx.execute("update head set rev = ?1, world = ?2", params![new, out]).map_err(sql)?;
        touch(&tx, author, ops, &next, &note)?;
        // the activity stream: what was built, where, and how long the engine took
        if author != HUMAN && author != extra::DATA {
            let count = |k: &str| ops.iter().filter(|o| o["op"] == k).count();
            let grew: usize = next.spaces.values().map(|s| s.as_object().map_or(0, |m| m.len())).sum::<usize>().saturating_sub(world.spaces.values().map(|s| s.as_object().map_or(0, |m| m.len())).sum());
            let mut parts = vec![];
            if grew > 0 { parts.push(format!("+{grew} object{}", if grew == 1 { "" } else { "s" })) }
            if count("patch") > 0 { parts.push(format!("{} changed", count("patch"))) }
            if count("delete") > 0 { parts.push(format!("{} removed", count("delete"))) }
            if count("define") + count("register") > 0 { parts.push(format!("{} new capabilit{}", count("define") + count("register"), if count("define") + count("register") == 1 { "y" } else { "ies" })) }
            if count("activate") > 0 { parts.push(format!("{} click{}", count("activate"), if count("activate") == 1 { "" } else { "s" })) }
            if restoring { parts.push("restored an earlier revision".into()) }
            let space = ops.iter().rev().find_map(|o| o["space"].as_str()).unwrap_or("origin");
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            let text = format!("{} in {space} · {ms:.1} ms", if parts.is_empty() { "updated".to_string() } else { parts.join(", ") });
            tx.execute("insert into activity (at, author, kind, space, text) values (unixepoch('subsec'), ?1, 'built', ?2, ?3)", params![author, space, text]).map_err(sql)?;
        }
        tx.commit().map_err(sql)?;
        // only what is safely in the file is remembered
        (seen.rev, seen.world) = (new, next.clone());
        drop(write);
        self.settle_needs(&next, author);
        Ok(Committed { revision: new, faults, rebased: rev - base, proposal: None })
    }

    /// Says where a participant is and what they are about to do, without changing the world.
    pub fn announce(&mut self, author: &str, space: &str, at: Option<(f64, f64)>, intent: &str) -> Result<(), Reject> {
        if !medium_kernel::is_ident(author) {
            return Err(Reject::new("malformed_request", "author must be a short identifier"));
        }
        let (x, y) = at.unwrap_or((450.0, 270.0));
        let _ = self.db.execute("delete from presence where author = 'agent' and ?1 != 'agent'", params![author]);
        self.db.execute("insert or replace into presence values (?1, ?2, ?3, ?4, ?5, unixepoch('subsec'))", params![author, space, x, y, intent.chars().take(120).collect::<String>()]).map_err(sql)?;
        if author != HUMAN {
            self.record(author, "intent", space, intent);
        }
        Ok(())
    }
    /// Notes that some agent is looking at the world right now, so a person sees activity from the
    /// first read, before anything is written. Reads carry no author: the most recently active
    /// agent is assumed, or a generic one.
    pub fn note_activity(&mut self, space: &str, intent: &str) {
        let recent: Option<(String, String, f64, f64)> = self.db
            .query_row("select author, space, x, y from presence where author != ?1 and unixepoch('subsec') - at < 900 order by at desc limit 1", params![HUMAN], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional().ok().flatten();
        let (author, x, y) = match recent {
            Some((a, s, x, y)) if s == space => (a, x, y),
            Some((a, ..)) => (a, 450.0, 150.0),
            None => ("agent".to_string(), 450.0, 150.0),
        };
        let _ = self.db.execute("insert or replace into presence values (?1, ?2, ?3, ?4, ?5, unixepoch('subsec'))", params![author, space, x, y, intent]);
        self.record(&author, "read", space, intent);
    }

    /// Appends one line to the activity stream. Repeats of the same line within a few seconds are dropped.
    pub fn record(&mut self, author: &str, kind: &str, space: &str, text: &str) {
        let text: String = text.chars().take(280).collect();
        let dup: bool = self.db.query_row("select count(*) from (select author, kind, text, at from activity order by id desc limit 1) where author = ?1 and kind = ?2 and text = ?3 and unixepoch('subsec') - at < 4", params![author, kind, text], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0;
        if !dup && !text.trim().is_empty() {
            let _ = self.db.execute("insert into activity (at, author, kind, space, text) values (unixepoch('subsec'), ?1, ?2, ?3, ?4)", params![author, kind, space, text]);
            let _ = self.db.execute("delete from activity where id < (select max(id) from activity) - 2000", []);
        }
    }
    /// The newest lines of the activity stream, oldest first: (id, seconds ago, author, kind, space, text).
    pub fn activity(&self, limit: i64) -> Vec<(i64, f64, String, String, String, String)> {
        let Ok(mut q) = self.db.prepare("select id, unixepoch('subsec') - at, author, kind, space, text from activity order by id desc limit ?1") else { return vec![] };
        let mut rows: Vec<_> = q.query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map(|r| r.flatten().collect()).unwrap_or_default();
        rows.reverse();
        rows
    }
    /// The author reads are attributed to: whoever was most recently active, else a generic agent.
    pub fn current_agent(&self) -> String {
        self.db.query_row("select author from presence where author != ?1 and unixepoch('subsec') - at < 900 order by at desc limit 1", params![HUMAN], |r| r.get(0)).unwrap_or_else(|_| "agent".to_string())
    }
    pub fn presence(&self, within_seconds: f64) -> Result<Vec<Presence>, Reject> {
        let mut q = self.db.prepare("select author, space, x, y, intent, unixepoch('subsec') - at from presence where unixepoch('subsec') - at <= ?1 order by author").map_err(sql)?;
        let rows = q.query_map(params![within_seconds], |r| Ok(Presence { author: r.get(0)?, space: r.get(1)?, x: r.get(2)?, y: r.get(3)?, intent: r.get(4)?, age_seconds: r.get(5)? })).map_err(sql)?;
        rows.collect::<Result<_, _>>().map_err(sql)
    }

    pub fn proposals(&self, status: &str) -> Result<Vec<Proposal>, Reject> {
        let mut q = self.db.prepare("select id, author, note, ops, status from proposal where status = ?1 order by id").map_err(sql)?;
        let rows = q.query_map(params![status], |r| {
            let ops: String = r.get(3)?;
            Ok(Proposal { id: r.get(0)?, author: r.get(1)?, note: r.get(2)?, ops: serde_json::from_str(&ops).unwrap_or_default(), status: r.get(4)? })
        }).map_err(sql)?;
        rows.collect::<Result<_, _>>().map_err(sql)
    }
    /// A person accepts or rejects a pending proposal. Accepting applies it to the current world under its author's name.
    pub fn decide(&mut self, id: i64, accept: bool) -> Result<Option<Committed>, Reject> {
        let tx = rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        let (author, ops, base): (String, String, Option<i64>) = tx.query_row(
            "select p.author,p.ops,a.base from proposal p left join adaptation a on a.proposal_id=p.id
             where p.id=?1 and p.status='pending'", [id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))
            .optional().map_err(sql)?.ok_or_else(|| Reject::new("unknown_proposal", format!("there is no pending proposal {id}")))?;
        if base.is_some() { self.record_actor(true)?; }
        if !accept {
            tx.execute("update proposal set status = 'rejected' where id = ?1", [id]).map_err(sql)?;
            tx.commit().map_err(sql)?;
            return Ok(None);
        }
        let ops: Vec<J> = serde_json::from_str(&ops).map_err(|_| Reject::new("invalid_proposal","Cannot read this proposal"))?;
        let (head,text):(i64,String) = tx.query_row("select rev,world from head", [], |r| Ok((r.get(0)?,r.get(1)?))).map_err(sql)?;
        if base.is_some_and(|b| b!=head) {
            tx.execute("update proposal set status='stale' where id=?1",[id]).map_err(sql)?;
            tx.commit().map_err(sql)?;
            return Err(Reject::new("stale_proposal","The app changed. Request a fresh preview."));
        }
        let outcome = if ops.iter().any(|o| o["op"] == "restore") {
            world_at(&tx, ops[0]["revision"].as_i64().unwrap_or(-1)).and_then(|w| w.validate().map(|f| (w, f)))
        } else {
            apply_batch(&parse(&text)?, &ops)
        };
        let (next, faults) = match outcome {
            Ok(v) => v,
            Err(e) => {
                tx.execute("update proposal set status = 'stale' where id = ?1", params![id]).map_err(sql)?;
                tx.commit().map_err(sql)?;
                return Err(Reject::new("stale_proposal", format!("the world has changed and this proposal no longer applies: {}", e.message)));
            }
        };
        let (new, out) = (head + 1, next.to_json().to_string());
        tx.execute("insert into log (rev, author, note, ops) values (?1, ?2, ?3, ?4)", params![new, author, format!("{} (accepted)", note_for(&ops)), J::Array(ops.clone()).to_string()]).map_err(sql)?;
        tx.execute("insert or replace into snapshot values (?1, ?2)", params![new, out]).map_err(sql)?;
        tx.execute("update head set rev = ?1, world = ?2", params![new, out]).map_err(sql)?;
        tx.execute("update proposal set status = 'accepted' where id = ?1", params![id]).map_err(sql)?;
        tx.commit().map_err(sql)?;
        Ok(Some(Committed { revision: new, faults, rebased: 0, proposal: None }))
    }

    /// `ask`: authors other than the person can only propose changes to this space. `open`: anyone may commit.
    pub fn set_policy(&mut self, space: &str, mode: &str) -> Result<(), Reject> {
        match mode {
            "ask" => self.db.execute("insert or replace into policy values (?1, 'ask')", params![space]),
            "open" => self.db.execute("delete from policy where space = ?1", params![space]),
            _ => return Err(Reject::new("malformed_request", "policy is ask or open")),
        }
        .map_err(sql)?;
        Ok(())
    }
    pub fn policies(&self) -> Result<Vec<String>, Reject> {
        let mut q = self.db.prepare("select space from policy where mode = 'ask' order by space").map_err(sql)?;
        q.query_map([], |r| r.get(0)).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)
    }
}

/// Records where an author just acted: the centre of the last entity they touched.
fn touch(db: &Connection, author: &str, ops: &[J], world: &World, intent: &str) -> Result<(), Reject> {
    let Some((space, id)) = ops.iter().rev().find_map(|o| Some((o["space"].as_str()?.to_string(), o["id"].as_str().unwrap_or("").to_string()))) else { return Ok(()) };
    let at = world.space(&space).ok().and_then(|n| medium_kernel::project_in(n, &world.library, 0.0, &medium_kernel::layout::Estimate, &medium_kernel::Ambient::default()).ok()).and_then(|p| p.centre_of(&id)).unwrap_or((450.0, 270.0));
    let _ = db.execute("delete from presence where author = 'agent' and ?1 != 'agent'", params![author]);
    db.execute("insert or replace into presence values (?1, ?2, ?3, ?4, ?5, unixepoch('subsec'))", params![author, space, at.0, at.1, intent.chars().take(120).collect::<String>()]).map_err(sql)?;
    Ok(())
}

fn parse(text: &str) -> Result<World, Reject> {
    World::from_json(serde_json::from_str(text).map_err(|e| Reject::new("storage", e.to_string()))?)
}

fn world_at(db: &Connection, rev: i64) -> Result<World, Reject> {
    let head: i64 = db.query_row("select rev from head", [], |r| r.get(0)).map_err(sql)?;
    if rev < 0 || rev > head {
        return Err(Reject::new("unknown_revision", format!("revision {rev} does not exist; history runs from 0 to {head}")));
    }
    let (from, text): (i64, String) = db.query_row("select rev, world from snapshot where rev <= ?1 order by rev desc limit 1", params![rev], |r| Ok((r.get(0)?, r.get(1)?))).map_err(sql)?;
    let mut world = parse(&text)?;
    let mut q = db.prepare("select ops from log where rev > ?1 and rev <= ?2 order by rev").map_err(sql)?;
    let batches: Vec<String> = q.query_map(params![from, rev], |r| r.get(0)).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)?;
    for b in batches {
        let ops: Vec<J> = serde_json::from_str(&b).map_err(|e| Reject::new("storage", e.to_string()))?;
        world = apply_batch(&world, &ops)?.0;
    }
    Ok(world)
}

pub fn faults_json(faults: &[FaultNote]) -> J {
    J::Array(faults.iter().map(|f| json!({ "at": f.at, "message": f.message })).collect())
}
