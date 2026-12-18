//! Saved queries can feed ordinary list states. The view definition lives
//! outside the scene. Removing a screen cannot remove the underlying data.
use super::*;
use std::collections::HashSet;

pub(super) fn load(db: &Connection, view: &str) -> Result<J, Reject> {
    let body = db.query_row("SELECT body FROM record_views WHERE name=?1", [view], |r| r.get(0))
        .optional().map_err(sql)?.ok_or_else(|| Reject::new("unknown_view", view))?;
    decode(body)
}

pub(super) fn define(db: &Connection, op: &J) -> Result<J, Reject> {
    only(op, &["op", "name", "query", "description"])?;
    let view = name(op, "name")?;
    if view.len() > 56 {
        return Err(invalid("view names can have up to 56 characters"));
    }
    let q = &op["query"];
    only(q, &["type", "select", "where", "include"])?;
    let columns = q["select"].as_array().ok_or_else(|| invalid("saved views require select"))?;
    let mut names = HashSet::new();
    if columns.len() > 32 || columns.iter().any(|k| !names.insert(k.as_str())) {
        return Err(invalid("select up to 32 distinct fields"));
    }
    let description = op["description"].as_str().filter(|s| !s.trim().is_empty() && s.len() <= 512)
        .ok_or_else(|| invalid("describe the view in 1..512 bytes"))?;
    query::query(db, q)?;
    let count = db.execute("INSERT OR IGNORE INTO record_views(name,description,body) VALUES(?1,?2,?3)",
        params![view, description, q.to_string()]).map_err(sql)?;
    if count == 0 { return Err(Reject::new("view_exists", view)); }
    Ok(op.clone())
}

impl Store {
    /// All rows or an explicit error. Never pass a partial page off as a complete list.
    pub(crate) fn view_literal(&self, view: &str) -> Result<J, Reject> {
        self.record_actor(false)?;
        let tx = &self.db;
        let mut q = load(tx, view)?;
        q["limit"] = json!(100);
        let page = query::query(tx, &q)?;
        if !page["next"].is_null() {
            return Err(Reject::new("limit", "view exceeds 100 rows, narrow its filter"));
        }
        let mut result = vec![json!("list")];
        for row in page["rows"].as_array().unwrap() {
            let mut cells = vec![json!("list"), row["id"].clone()];
            for field in q["select"].as_array().unwrap() {
                let value = &row["fields"][field.as_str().unwrap()];
                cells.push(if value.is_null() {json!("")} else {value.clone()});
            }
            for alias in q["include"].as_object().into_iter().flat_map(|m| m.keys()) {
                let mut ids = vec![json!("list")];
                ids.extend(row["related"][alias].as_array().unwrap().iter().cloned());
                cells.push(J::Array(ids));
            }
            result.push(J::Array(cells));
        }
        let value = J::Array(result);
        if value.to_string().len() > 256 * 1024 {
            return Err(Reject::new("limit", "view exceeds 256 KiB, narrow its selection"));
        }
        Ok(value)
    }
}
