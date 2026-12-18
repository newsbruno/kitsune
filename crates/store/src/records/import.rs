//! Explicit copy-in from one revision of a shaped list. No automatic mappings,
//! generated IDs, mutations to the source space, or two-way synchronization.
use super::*;
use medium_kernel::{World, project};

pub(super) fn expand(db: &Connection, ops: &[J]) -> Result<Vec<J>, Reject> {
    let (revision, text): (i64, String) = db
        .query_row("SELECT rev, world FROM head", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(sql)?;
    let world = World::from_json(decode(text)?)?;
    let mut expanded = Vec::new();
    for op in ops {
        if op["op"] != "import" {
            expanded.push(op.clone());
            continue;
        }
        only(op, &["op", "type", "space", "id", "revision"])?;
        if op["revision"].as_i64() != Some(revision) {
            return Err(Reject::new("conflict", format!("source world is at revision {revision}")));
        }
        let kind = name(op, "type")?;
        let nodes = world.space(name(op, "space")?)?;
        let id = name(op, "id")?;
        let state = nodes.get(id).ok_or_else(|| Reject::new("unknown_entity", id))?;
        let shape = &state["shape"];
        if state["kind"] != "state" || shape[0] != "list" || shape[1][0] != "row" {
            return Err(invalid("import requires a list of named rows").at(id));
        }
        let mut columns = Vec::new();
        for column in shape[1].as_array().unwrap().iter().skip(1) {
            let key = column[0].as_str().ok_or_else(|| invalid("unnamed column"))?;
            if columns.contains(&key) {
                return Err(invalid(format!("duplicate column {key}")));
            }
            columns.push(key);
        }
        if !columns.contains(&"id") {
            return Err(invalid("import needs an explicit id column"));
        }
        let projected = project(nodes, &world.library, 0.0)?;
        let source = projected.resolved(id).ok_or_else(|| invalid("unresolved source"))?;
        let rows = source["value"].as_array().filter(|rows| !rows.is_empty())
            .ok_or_else(|| invalid("expected a nonempty list"))?;
        for row in rows {
            let cells = row.as_array().filter(|c| c.len() == columns.len())
                .ok_or_else(|| invalid("row does not match column count"))?;
            let mut body = json!({});
            for (key, value) in columns.iter().zip(cells) {
                body[*key] = value.clone();
            }
            let record_id = name(&body, "id")?.to_owned();
            body.as_object_mut().unwrap().remove("id");
            expanded.push(json!({"op":"put", "type":kind, "id":record_id, "version":0, "fields":body}));
            if expanded.len() > 512 {
                return Err(invalid("import exceeds 512 expanded operations"));
            }
        }
    }
    if expanded.len() > 512 || serde_json::to_vec(&expanded).map_or(true, |v| v.len() > 1_048_576) {
        return Err(invalid("import exceeds batch limits"));
    }
    Ok(expanded)
}
