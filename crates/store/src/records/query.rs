//! Bounded, snapshot-consistent queries. All user-provided values are bound
//! parameters. Relationship lookups use the reverse link index.
use super::*;
use rusqlite::params_from_iter;

fn filters(schema: &J, filter: Option<&J>, args: &mut Vec<String>) -> Result<String, Reject> {
    let mut conditions = String::new();
    if let Some(filter) = filter {
        for (key, value) in filter.as_object().ok_or_else(|| invalid("where must be an object"))? {
            if key == "id" {
                args.push(name(filter, "id")?.to_owned());
                conditions.push_str(" AND r.id=?");
            } else {
                let spec = schema.get(key).ok_or_else(|| invalid(format!("unknown filter {key}")))?;
                records::check_value(spec, value).map_err(|err| err.at(key))?;
                args.push(format!("$.\"{key}\""));
                args.push(value.to_string());
                conditions.push_str(" AND json_extract(r.body,?) IS json_extract(?,'$')");
            }
        }
    }
    Ok(conditions)
}

struct Related {
    alias: String,
    source: String,
    statement: String,
    args: Vec<String>,
}

impl Related {
    fn new(db: &Connection, kind: &str, schema: &J, alias: &str, spec: &J) -> Result<Self, Reject> {
        only(spec, &["type", "field", "on", "where"])?;
        let child = name(spec, "type")?;
        let field = name(spec, "field")?;
        let on = if spec.get("on").is_some() {name(spec, "on")?} else {"id"};
        let target = if on == "id" {kind} else {schema[on]["ref"].as_str().ok_or_else(|| invalid("on must name an ID or reference"))?};
        let other = fields(db, child)?;
        if other[field]["ref"] != target || !medium_kernel::is_ident(alias) {
            return Err(invalid(format!("invalid relationship {alias}")));
        }
        let mut args = vec![target.to_owned(), child.to_owned(), field.to_owned()];
        let conditions = filters(&other, spec.get("where"), &mut args)?;
        let statement = format!("SELECT l.id FROM record_links l JOIN records r ON r.kind=l.kind AND r.id=l.id
            WHERE l.target=? AND l.kind=? AND l.field=? {conditions} AND l.target_id=? ORDER BY l.id LIMIT 101");
        Ok(Self { alias: alias.to_owned(), source: on.to_owned(), statement, args })
    }

    fn evidence(&self, db: &Connection, row: &J) -> Result<J, Reject> {
        let Some(id) = row[&self.source].as_str() else {return Ok(json!([]))};
        let mut q = db.prepare_cached(&self.statement).map_err(sql)?;
        let params = params_from_iter(self.args.iter().map(String::as_str).chain([id]));
        let ids = q.query_map(params, |r| r.get::<_, String>(0)).map_err(sql)?.collect::<Result<Vec<_>, _>>().map_err(sql)?;
        if ids.len() > 100 {
            return Err(Reject::new("limit", "more than 100 related rows; narrow the relationship filter"));
        }
        Ok(json!(ids))
    }
}

pub(super) fn query(db: &Connection, req: &J) -> Result<J, Reject> {
    only(req, &["type", "where", "include", "limit", "after", "at", "select"])?;
    let kind = name(req, "type")?;
    let schema = fields(db, kind)?;
    let limit = req.get("limit").unwrap_or(&json!(25)).as_u64().filter(|n| (1..=100).contains(n))
        .ok_or_else(|| invalid("limit must be 1..100"))?;
    let after = if req.get("after").is_some() {name(req, "after")?} else {""};
    if !after.is_empty() || req.get("at").is_some() {
        check_base(db, req)?;
    }
    let mut related = vec![];
    if let Some(include) = req.get("include") {
        for (alias, spec) in include.as_object().filter(|m| m.len() <= 8).ok_or_else(|| invalid("expected up to eight relationships"))? {
            related.push(Related::new(db, kind, &schema, alias, spec)?);
        }
    }
    let mut select = vec![];
    if let Some(list) = req.get("select") {
        for item in list.as_array().ok_or_else(|| invalid("select expects field names"))? {
            let key = item.as_str().filter(|k| schema.get(*k).is_some()).ok_or_else(|| invalid("unknown selection"))?;
            select.push(key);
        }
    }
    let mut args = vec![kind.to_owned(), after.to_owned()];
    let conditions = filters(&schema, req.get("where"), &mut args)?;
    let statement = format!("SELECT id,version,body FROM records r WHERE r.kind=? AND r.id>? {conditions} ORDER BY r.id LIMIT {}", limit + 1);
    let mut q = db.prepare(&statement).map_err(sql)?;
    let mut rows = q.query(params_from_iter(args)).map_err(sql)?;
    let mut result = vec![];
    let mut next = J::Null;
    let mut last = String::new();
    while let Some(row) = rows.next().map_err(sql)? {
        if result.len() == limit as usize {
            next = json!(last);
            break;
        }
        last = row.get(0).map_err(sql)?;
        let version: i64 = row.get(1).map_err(sql)?;
        let mut body = decode(row.get(2).map_err(sql)?)?;
        body["id"] = json!(last);
        let mut evidence = json!({});
        for rel in &related {
            evidence[&rel.alias] = rel.evidence(db, &body)?;
        }
        body.as_object_mut().unwrap().retain(|k, _| k != "id" && (req.get("select").is_none() || select.contains(&k.as_str())));
        result.push(json!({"id": last, "version": version, "fields": body, "related": evidence}));
    }
    Ok(json!({"at": sequence(db)?, "rows": result, "next": next}))
}

impl Store {
    pub fn record_schema(&self) -> Result<J, Reject> {
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(false)?;
        let mut types = json!({});
        let mut q = tx.prepare("SELECT kind,fields FROM record_types ORDER BY kind").map_err(sql)?;
        let mut rows = q.query([]).map_err(sql)?;
        while let Some(r) = rows.next().map_err(sql)? {
            let kind: String = r.get(0).map_err(sql)?;
            types[kind] = decode(r.get(1).map_err(sql)?)?;
        }
        let mut views = json!({});
        let mut stmt = tx.prepare("SELECT name,description,body FROM record_views ORDER BY name").map_err(sql)?;
        let mut rows = stmt.query([]).map_err(sql)?;
        while let Some(row) = rows.next().map_err(sql)? {
            let key: String = row.get(0).map_err(sql)?;
            let description: String = row.get(1).map_err(sql)?;
            views[key] = json!({"description": description, "query": decode(row.get(2).map_err(sql)?)?});
        }
        Ok(json!({"at": sequence(&tx)?, "types": types, "views": views}))
    }

    pub fn record_query(&self, req: &J) -> Result<J, Reject> {
        let tx = self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(false)?;
        if req.get("view").is_some() {
            only(req, &["view", "after", "at", "limit"])?;
            let mut spec = views::load(&tx, name(req, "view")?)?;
            for k in ["after", "at", "limit"] {
                if let Some(value) = req.get(k) { spec[k] = value.clone(); }
            }
            return query(&tx, &spec);
        }
        query(&tx, req)
    }

    pub fn record_reviews(&self) -> Result<J, Reject> {
        self.record_actor(true)?;
        let mut q = self.db.prepare("SELECT id,actor,effects,json_extract(body,'$.reason') FROM record_reviews WHERE status='pending' ORDER BY id LIMIT 20").map_err(sql)?;
        let mut rows = q.query([]).map_err(sql)?;
        let mut pending = vec![];
        while let Some(row) = rows.next().map_err(sql)? {
            let id: i64 = row.get(0).map_err(sql)?;
            let actor: String = row.get(1).map_err(sql)?;
            pending.push(json!({"proposal": id, "actor": actor, "reason":row.get::<_,Option<String>>(3).map_err(sql)?, "effects": decode(row.get(2).map_err(sql)?)?}));
        }
        Ok(json!({"pending": pending}))
    }

    pub fn record_changes(&self, after: i64) -> Result<J, Reject> {
        self.record_actor(false)?;
        let mut q = self.db.prepare("SELECT seq,actor,request,created FROM record_events WHERE seq>?1 ORDER BY seq LIMIT 100").map_err(sql)?;
        let mut rows = q.query([after]).map_err(sql)?;
        let mut events = vec![];
        let mut cursor = after;
        while let Some(row) = rows.next().map_err(sql)? {
            cursor = row.get(0).map_err(sql)?;
            let actor: String = row.get(1).map_err(sql)?;
            let request: String = row.get(2).map_err(sql)?;
            let created: String = row.get(3).map_err(sql)?;
            events.push(json!({"at": cursor, "actor": actor, "request_id": request, "created": created}));
        }
        Ok(json!({"cursor": cursor, "events": events}))
    }
}
