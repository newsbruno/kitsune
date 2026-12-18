//! Organization records belong to the database, independently of space revisions.
//! Each database represents one organization. Record writes and their receipts
//! share a transaction, including the final validation of a reviewed proposal.
use crate::{Store, sql};
use medium_kernel::{Reject, records::{self, invalid, name, only}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value as J, json};
use std::collections::BTreeSet;

mod import;
mod query;
mod views;
mod watch;
mod automation;
mod scope;
mod delivery;
mod calendar;
mod studio;
mod discovery;
mod pipeline;
mod rules;
mod memory;
mod outcomes;
mod trials;
pub use trials::{AppRule, AppChange};
mod process;
pub use process::Process;
pub use discovery::Area;
mod workspace;
pub use workspace::Snapshot;

fn decode(s: String) -> Result<J, Reject> {
    serde_json::from_str(&s).map_err(|e| Reject::new("storage", e.to_string()))
}

fn sequence(db: &Connection) -> Result<i64, Reject> {
    db.query_row("SELECT coalesce(max(seq),0) FROM record_events", [], |row| row.get(0)).map_err(sql)
}

fn fields(db: &Connection, kind: &str) -> Result<J, Reject> {
    let text = db.query_row("SELECT fields FROM record_types WHERE kind=?1", [kind], |row| row.get(0))
        .optional().map_err(sql)?.ok_or_else(|| Reject::new("unknown_type", kind).hint("inspect the record schema first"))?;
    decode(text)
}

fn check_base(db: &Connection, req: &J) -> Result<(), Reject> {
    let at = sequence(db)?;
    if req["at"].as_i64() != Some(at) {
        return Err(Reject::new("stale_evidence", format!("record cursor is {at}")).hint("repeat the query and reconsider the change"));
    }
    Ok(())
}

// Versions include the last change to incoming links. Creating a follow-up
// invalidates a pending proposal for the same deal even if its body is identical.
fn dependencies(db: &Connection, ops: &[J]) -> Result<J, Reject> {
    let mut keys = BTreeSet::new();
    for op in ops {
        let kind = name(op, "type")?;
        let id = name(op, "id")?;
        keys.insert((kind.to_owned(), id.to_owned()));
        let mut prior = db.prepare_cached("SELECT target,target_id FROM record_links WHERE kind=?1 AND id=?2").map_err(sql)?;
        let links = prior.query_map(params![kind,id], |r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(sql)?;
        for link in links { keys.insert(link.map_err(sql)?); }
        let schema = fields(db, kind)?;
        for (key, spec) in schema.as_object().unwrap() {
            if let (Some(target), Some(value)) = (spec["ref"].as_str(), op["fields"][key].as_str()) {
                keys.insert((target.to_owned(), value.to_owned()));
            }
        }
    }
    let mut versions = vec![];
    for (kind, id) in keys {
        let version: Option<(i64, i64)> = db.query_row(
            "SELECT version,linked_at FROM records WHERE kind=?1 AND id=?2",
            params![kind, id], |row| Ok((row.get(0)?, row.get(1)?))).optional().map_err(sql)?;
        versions.push(json!([kind, id, version]));
    }
    Ok(json!(versions))
}

fn put(db: &Connection, op: &J, seq: i64) -> Result<J, Reject> {
    only(op, &["op", "type", "id", "version", "fields"])?;
    let kind = name(op, "type")?;
    let id = name(op, "id")?;
    let schema = fields(db, kind)?;
    let body = &op["fields"];
    records::validate(schema.as_object().unwrap(), body)?;
    let old: Option<(i64, String)> = db.query_row(
        "SELECT version,body FROM records WHERE kind=?1 AND id=?2", params![kind, id],
        |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(sql)?;
    let version = old.as_ref().map_or(0, |r| r.0);
    if op["version"].as_i64() != Some(version) {
        return Err(Reject::new("record_conflict", format!("{kind}/{id} is at version {version}")));
    }
    db.execute("INSERT INTO records(kind,id,version,body) VALUES(?1,?2,?3,?4)
        ON CONFLICT(kind,id) DO UPDATE SET version=excluded.version,body=excluded.body",
        params![kind, id, version + 1, body.to_string()]).map_err(sql)?;
    let before = old.map(|(_, s)|decode(s)).transpose()?;
    for (key, spec) in schema.as_object().unwrap() {
        let Some(target) = spec["ref"].as_str() else { continue };
        let prior = before.as_ref().and_then(|b| b[key].as_str());
        let next = body[key].as_str();
        // Even an unchanged link may have changed meaning (e.g. task completed).
        for target_id in prior.into_iter().chain(next) {
            if db.execute("UPDATE records SET linked_at=?3 WHERE kind=?1 AND id=?2",
                params![target, target_id, seq]).map_err(sql)? == 0 {
                return Err(Reject::new("missing_reference", format!("{target}/{target_id}")).at(key));
            }
        }
        if prior == next { continue; }
        db.execute("DELETE FROM record_links WHERE kind=?1 AND id=?2 AND field=?3", params![kind, id, key]).map_err(sql)?;
        if let Some(target_id) = next {
            db.execute("INSERT INTO record_links(kind,id,field,target,target_id) VALUES(?1,?2,?3,?4,?5)",
                params![kind, id, key, target, target_id]).map_err(sql)?;
        }
    }
    Ok(json!({"type": kind, "id": id, "version": version + 1, "before": before, "after": body}))
}

fn apply(db: &Connection, ops: &[J], seq: i64) -> Result<J, Reject> {
    let mut effects = vec![];
    let mut seen = BTreeSet::new();
    for (index, op) in ops.iter().enumerate() {
        let result = (|| {
            if op["op"] == "watch" { return watch::define(db, op); }
            if op["op"] == "view" { return views::define(db, op); }
            let kind = name(op, "type")?;
            match op["op"].as_str() {
                Some("define") => {
                    only(op, &["op", "type", "fields"])?;
                    records::schema(&op["fields"])?;
                    let changed = db.execute("INSERT OR IGNORE INTO record_types(kind,fields) VALUES(?1,?2)",
                        params![kind, op["fields"].to_string()]).map_err(sql)?;
                    if changed == 0 {
                        return Err(Reject::new("type_exists", kind));
                    }
                    for field in op["fields"].as_object().unwrap().values() {
                        if let Some(target) = field["ref"].as_str() {
                            fields(db, target)?;
                        }
                    }
                    Ok(op.clone())
                }
                Some("put") => {
                    if !seen.insert((kind, name(op, "id")?)) {
                        return Err(invalid("duplicate record in batch"));
                    }
                    put(db, op, seq)
                }
                _ => Err(invalid("expected define, view or put")),
            }
        })();
        effects.push(result.map_err(|mut e| {e.op = Some(index); e})?);
    }
    Ok(J::Array(effects))
}

fn queue(tx:&Connection,actor:&str,req:&J)->Result<J,Reject>{
    let ops=req["ops"].as_array().ok_or_else(||invalid("expected operations"))?;
    let key=name(req,"request_id")?;
    let seq=sequence(tx)?+1;
    tx.execute_batch("SAVEPOINT preview").map_err(sql)?;
    let effects = apply(tx, ops, seq)?;
    tx.execute_batch("ROLLBACK TO preview; RELEASE preview").map_err(sql)?;
    let deps = dependencies(tx, ops)?;
    tx.execute("INSERT INTO record_reviews(actor,request,body,dependencies,effects) VALUES(?1,?2,?3,?4,?5)",
        params![actor, key, req.to_string(), deps.to_string(), effects.to_string()]).map_err(sql)?;
    Ok(json!({"proposal": tx.last_insert_rowid(), "effects": effects}))
}

fn log(db: &Connection, actor: &str, req: &J, effects: &J) -> Result<J, Reject> {
    db.execute("INSERT INTO record_events(actor,request,body,effects) VALUES(?1,?2,?3,?4)",
        params![actor, name(req, "request_id")?, req.to_string(), effects.to_string()]).map_err(sql)?;
    let cursor = db.last_insert_rowid();
    outcomes::observe(db,cursor,effects)?;
    trials::observe(db)?;
    watch::refresh(db, effects, cursor)?;
    Ok(json!({"at": cursor, "effects": effects}))
}

impl Store {
    pub fn record_cursor(&self)->Result<i64,Reject>{sequence(&self.db)}

    pub(crate) fn init_records(&self) -> Result<(), Reject> {
        self.db.execute_batch(memory::INIT).map_err(sql)?;
        self.db.execute_batch(outcomes::INIT).map_err(sql)?;
        self.db.execute_batch(trials::INIT).map_err(sql)?;
        self.db.execute_batch(rules::INIT).map_err(sql)?;
        self.db.execute_batch(delivery::INIT).map_err(sql)?;
        self.db.execute_batch(calendar::INIT).map_err(sql)?;
        self.db.execute_batch(automation::INIT).map_err(sql)?;
        self.db.execute_batch("
        CREATE TABLE IF NOT EXISTS record_watches(name TEXT PRIMARY KEY,rule TEXT NOT NULL,cursor INTEGER NOT NULL,result TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS record_identity(slot INTEGER PRIMARY KEY CHECK(slot=1),token TEXT NOT NULL);
        INSERT OR IGNORE INTO record_identity SELECT 1,lower(hex(randomblob(16))) WHERE NOT EXISTS(SELECT 1 FROM record_identity);
        CREATE TABLE IF NOT EXISTS record_views(name TEXT PRIMARY KEY,description TEXT NOT NULL,body TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS record_types(kind TEXT PRIMARY KEY, fields TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS records(kind TEXT,id TEXT,version INTEGER NOT NULL,body TEXT NOT NULL,
            linked_at INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(kind,id));
        CREATE TABLE IF NOT EXISTS record_links(kind TEXT,id TEXT,field TEXT,target TEXT,target_id TEXT,
            PRIMARY KEY(kind,id,field));
        CREATE INDEX IF NOT EXISTS incoming_records ON record_links(target,target_id,kind,field,id);
        CREATE TABLE IF NOT EXISTS record_events(seq INTEGER PRIMARY KEY, actor TEXT NOT NULL,
            request TEXT UNIQUE, body TEXT NOT NULL,effects TEXT NOT NULL, created TEXT DEFAULT CURRENT_TIMESTAMP);
        CREATE TABLE IF NOT EXISTS record_reviews(id INTEGER PRIMARY KEY,actor TEXT NOT NULL,
            request TEXT UNIQUE,body TEXT NOT NULL,dependencies TEXT NOT NULL,effects TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending', receipt TEXT);
        CREATE INDEX IF NOT EXISTS record_pending ON record_reviews(id) WHERE status='pending';
        ").map_err(sql)
    }

    pub(crate) fn record_actor(&self, owner: bool) -> Result<String, Reject> {
        let seat = self.seat();
        if seat.is_none() && self.db.query_row("SELECT EXISTS(SELECT 1 FROM member)", [], |r| r.get::<_, bool>(0)).map_err(sql)? {
            return Err(Reject::new("not_allowed", "a current seat is required"));
        }
        if self.acting.as_ref().is_some_and(|id| seat.as_ref().map(|s| &s.0) != Some(id)) {
            return Err(Reject::new("not_allowed", "unknown seat"));
        }
        if owner {
            self.may("manage")?;
        }
        Ok(seat.map(|s| s.0).unwrap_or_else(|| "local".into()))
    }

    pub fn record_write(&mut self, req: &J, propose: bool) -> Result<J, Reject> {
        self.write_as(req,propose,None,None)
    }

    fn write_as(&mut self, req:&J, propose:bool, expected:Option<(&str,&str,usize)>,decision:Option<&J>)->Result<J,Reject>{

        only(req, &["request_id", "at", "ops", "reason", "company"])?;
        if req.get("reason").is_some_and(|v| !v.as_str().is_some_and(|s|!s.trim().is_empty() && s.len()<=512)) {return Err(invalid("invalid reason"))}
        let key = name(req, "request_id")?;
        let ops = req["ops"].as_array().filter(|v| (1..=512).contains(&v.len()))
            .ok_or_else(|| invalid("expected 1 to 512 operations"))?;
        if req.to_string().len() > 1_048_576 {
            return Err(invalid("record batch exceeds 1 MiB"));
        }
        let tx = rusqlite::Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate).map_err(sql)?;
        let actor = self.record_actor(!propose)?;
        if decision.is_some_and(|p|p["actor"]!=actor){return Err(invalid("Owner changed. Review the action again."))}
        if let Some((id,token,count))=expected{
            if id!=actor{return Err(invalid("The approving owner changed."))}
            rules::receipt(&tx,id,token,count)?;
        }

        if req.get("company").is_some() && req["company"] != workspace::identity(&tx)? {
            return Err(invalid("this draft belongs to a different company"));
        }
        if propose {
            self.may("build")?;
        }
        let previous: Option<(String, String, String, i64)> = tx.query_row(
            "SELECT actor,body,effects,id FROM record_reviews WHERE request=?1",
            [key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional().map_err(sql)?;
        if let Some((who, body, effects, id)) = previous {
            if propose && actor == who && decode(body)? == *req {
                return Ok(json!({"proposal": id, "effects": decode(effects)?}));
            }
            return Err(Reject::new("request_conflict", key));
        }
        let committed: Option<(String, String, String, i64)> = tx.query_row(
            "SELECT actor,body,effects,seq FROM record_events WHERE request=?1",
            [key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional().map_err(sql)?;
        if let Some((who, body, effects, seq)) = committed {
            if !propose && actor == who && decode(body)? == *req {
                return Ok(json!({"at": seq, "effects": decode(effects)?}));
            }
            return Err(Reject::new("request_conflict", key));
        }
        check_base(&tx, req)?;
        let expanded;
        let ops = if !propose && ops.iter().any(|op| op["op"] == "import") {
            expanded = import::expand(&tx, ops)?;
            expanded.as_slice()
        } else {
            ops.as_slice()
        };
        let seq = sequence(&tx)? + 1;
        let result = if propose {
            if ops.iter().any(|o| o["op"] != "put") {
                return Err(invalid("only owners can define types directly"));
            }
            queue(&tx,&actor,req)?
        } else {
            let effects = apply(&tx, ops, seq)?;
            let receipt=log(&tx, &actor, req, &effects)?;
            if let Some(plan)=decision{trials::enroll(&tx,seq,plan)?;memory::remember(&tx,seq,plan)?;}
            automation::refresh(&tx)?;
            receipt
        };
        tx.commit().map_err(sql)?;
        Ok(result)
    }

    pub fn record_decide(&mut self, id: i64, accept: bool) -> Result<J, Reject> {
        self.decide_with_delivery(id,accept,false)
    }

    pub fn approve_to_test_folder(&mut self,id:i64)->Result<J,Reject>{
        self.decide_with_delivery(id,true,true)
    }

    fn decide_with_delivery(&mut self,id:i64,accept:bool,export:bool)->Result<J,Reject>{
        let tx = rusqlite::Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate).map_err(sql)?;
        let actor = self.record_actor(true)?;
        let (body, deps, status, receipt, author): (String, String, String, Option<String>, String) = tx.query_row(
            "SELECT body,dependencies,status,receipt,actor FROM record_reviews WHERE id=?1", [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional().map_err(sql)?
            .ok_or_else(|| Reject::new("unknown_proposal", id.to_string()))?;
        let decision = if accept {"accepted"} else {"rejected"};
        if status == decision {
            return decode(receipt.ok_or_else(|| Reject::new("storage", "missing decision receipt"))?);
        }
        if status != "pending" {
            return Err(Reject::new("closed_proposal", status));
        }
        let mut result = json!({"proposal": id, "status": decision});
        if accept {
            if tx.query_row("SELECT EXISTS(SELECT 1 FROM sales_policy WHERE proposal=?)",[id],|r|r.get::<_,bool>(0)).map_err(sql)? {
                automation::refresh(&tx)?;
                if !tx.query_row("SELECT EXISTS(SELECT 1 FROM sales_policy WHERE proposal=?)",[id],|r|r.get::<_,bool>(0)).map_err(sql)? {
                    tx.commit().map_err(sql)?;
                    return Err(Reject::new("stale_evidence","The sales rule or owner changed."));
                }
            }
            let allowed: bool = tx.query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM member) OR EXISTS(SELECT 1 FROM member WHERE id=?1 AND role IN ('owner','builder'))",
                [author], |r| r.get(0)
            ).map_err(sql)?;
            if !allowed {
                return Err(Reject::new("not_allowed", "the proposer no longer has permission to build"));
            }
            let req = decode(body)?;
            let ops = req["ops"].as_array().unwrap();
            if dependencies(&tx, ops)? != decode(deps)? {
                tx.execute("UPDATE record_reviews SET status='stale' WHERE id=?1", [id]).map_err(sql)?;
                automation::refresh(&tx)?;
                tx.commit().map_err(sql)?;
                return Err(Reject::new("stale_evidence", "a proposed record, reference or incoming link changed").hint("query again and submit a fresh request ID"));
            }
            let effects = apply(&tx, ops, sequence(&tx)? + 1)?;
            result["receipt"] = log(&tx, &actor, &req, &effects)?;
            if export{
                result["delivery"]=delivery::enqueue(&tx,id,&actor,&result["receipt"])?;
            }
        }
        tx.execute("UPDATE record_reviews SET status=?1,receipt=?2 WHERE id=?3", params![decision, result.to_string(), id]).map_err(sql)?;
        automation::refresh(&tx)?;
        tx.commit().map_err(sql)?;
        Ok(result)
    }
}
