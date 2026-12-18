//! A watch classifies a saved view by evidence, without executing agent code.
//! Its materialized result and the write that changed it commit together.
use super::*;

pub(super) fn define(db: &Connection, op: &J) -> Result<J, Reject> {
    only(op, &["op","name","view","confirmed","hint","reason","total"])?;
    let key = name(op,"name")?;
    let q = views::load(db, name(op,"view")?)?;
    let direct = name(op,"confirmed")?;
    let rel = &q["include"][direct];
    if !rel.is_object() || rel.get("on").is_some_and(|on| on != "id") {
        return Err(invalid("confirmed must join the source record by ID"));
    }
    if let Some(total)=op.get("total"){
        only(total,&["field","limit"])?;
        let field=name(total,"field")?;
        let limit=name(total,"limit")?;
        if fields(db,name(rel,"type")?)?[field]!="number" || fields(db,name(&q,"type")?)?[limit]!="number"
            || !q["select"].as_array().is_some_and(|a|a.iter().any(|v|v==limit)) || op.get("hint").is_some(){
            return Err(invalid("A total requires a numeric field, a selected numeric limit and no hint."))
        }
    }
    if op.get("hint").is_some() {
        let hint = name(op,"hint")?;
        if hint == direct || !q["include"][hint].is_object() {
            return Err(invalid("hint must name a different relationship in the view"));
        }
    }
    if !op["reason"].as_str().is_some_and(|s| !s.trim().is_empty() && s.len()<=512) {
        return Err(invalid("give a reason for this rule in 1..512 bytes"));
    }
    if db.query_row("SELECT count(*) FROM record_watches",[],|r|r.get::<_,i64>(0)).map_err(sql)? >= 32 {
        return Err(invalid("at most 32 watches per company"));
    }
    if db.execute("INSERT OR IGNORE INTO record_watches(name,rule,cursor,result) VALUES(?1,?2,0,'[]')",
        params![key,op.to_string()]).map_err(sql)? == 0 {
        return Err(Reject::new("watch_exists",key));
    }
    Ok(op.clone())
}

fn evaluate(db: &Connection, rule: &J, mut q: J) -> Result<J, Reject> {
    let mut result = vec![];
    q["limit"] = json!(100);
    q["at"] = json!(sequence(db)?);
    loop {
        let page = query::query(db,&q)?;
        for row in page["rows"].as_array().unwrap() {
            let links = &row["related"];
            let any = |alias: &J| alias.as_str().is_some_and(|a| links[a].as_array().is_some_and(|l|!l.is_empty()));
            let status = if any(&rule["confirmed"]) { "covered" }
                else if any(&rule["hint"]) { "ambiguous" } else { "missing" };
            let mut item=json!({"type":q["type"],"id":row["id"],"version":row["version"],
                "status":status,"fields":row["fields"],"evidence":links});
            if let Some(total)=rule.get("total"){
                let alias=name(rule,"confirmed")?;
                let kind=name(&q["include"][alias],"type")?;
                let field=name(total,"field")?;
                let limit=row["fields"][name(total,"limit")?].as_f64().ok_or_else(||invalid("Invalid limit"))?;
                let mut stmt=db.prepare_cached("SELECT body FROM records WHERE kind=? AND id=?").map_err(sql)?;
                let mut sum=0.0;
                for id in links[alias].as_array().ok_or_else(||invalid("Missing evidence"))?{
                    let body=decode(stmt.query_row(params![kind,id.as_str()],|r|r.get(0)).map_err(sql)?)?;
                    sum+=body[field].as_f64().ok_or_else(||invalid("Expected numeric evidence"))?;
                }
                if !sum.is_finite() || !(limit-sum).is_finite(){return Err(Reject::new("limit","Total outside reporting range"))}
                item["total"]=json!(sum);
                item["remaining"]=json!(limit-sum);
                item["status"]=json!(if sum>limit{"over"}else if sum==limit{"at_limit"}else{"within"});
            }
            result.push(item);
        }
        if page["next"].is_null() {break}
        if result.len()>=500 {return Err(Reject::new("limit","watch exceeds 500 rows; narrow the view"))}
        q["after"] = page["next"].clone();
    }
    Ok(J::Array(result))
}

pub(super) fn refresh(db: &Connection, effects: &J, cursor: i64) -> Result<(), Reject> {
    let mut stmt = db.prepare("SELECT name,rule FROM record_watches ORDER BY name").map_err(sql)?;
    let rules = stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))
        .map_err(sql)?.collect::<Result<Vec<_>,_>>().map_err(sql)?;
    for (key,body) in rules {
        let rule = decode(body)?;
        let q = views::load(db,name(&rule,"view")?)?;
        let touched = effects.as_array().unwrap().iter().any(|e|
            (e["op"]=="watch" && e["name"]==key) || e["type"]==q["type"] ||
            q["include"].as_object().unwrap().values().any(|r|r["type"]==e["type"]));
        if !touched { continue }
        // Never silently report partial coverage, or block company writes on a reporting limit.
        let result = match evaluate(db,&rule,q) {
            Ok(rows) => {
                let body = rows.to_string();
                if body.len()>1_048_576 {json!({"error":"watch exceeds 1 MiB"}).to_string()} else {body}
            }
            Err(e) if e.code=="limit" => json!({"error":e.message}).to_string(),
            Err(e) => return Err(e),
        };
        db.execute("UPDATE record_watches SET cursor=?2,result=?3 WHERE name=?1",params![key,cursor,result]).map_err(sql)?;
    }
    Ok(())
}

pub(super) fn read(db: &Connection) -> Result<J, Reject> {
    let mut stmt = db.prepare("SELECT name,rule,cursor,result FROM record_watches ORDER BY name").map_err(sql)?;
    let mut rows=stmt.query([]).map_err(sql)?;
    let mut watches=json!({});
    while let Some(r)=rows.next().map_err(sql)? {
        let key:String=r.get(0).map_err(sql)?;
        watches[key]=json!({"rule":decode(r.get(1).map_err(sql)?)?,
            "evaluated_at":r.get::<_,i64>(2).map_err(sql)?,"rows":decode(r.get(3).map_err(sql)?)?});
    }
    Ok(watches)
}

impl Store {
    pub fn record_watch(&self) -> Result<J, Reject> {
        let tx=self.db.unchecked_transaction().map_err(sql)?;
        self.record_actor(false)?;
        Ok(json!({"at":sequence(&tx)?,"watches":read(&tx)?}))
    }

    /// No log, proposal or persistent state. Dropping the transaction rolls everything back.
    pub fn record_simulate(&self, req:&J) -> Result<J, Reject> {
        only(req,&["at","ops","request_id","company","reason"])?;
        let ops=req["ops"].as_array().filter(|v|(1..=512).contains(&v.len()) && v.iter().all(|op|op["op"]=="put"))
            .ok_or_else(||invalid("simulate expects 1..512 puts"))?;
        if req.to_string().len()>1_048_576 {return Err(invalid("simulation exceeds 1 MiB"))}
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        self.record_actor(false)?;
        self.may("build")?;
        if req.get("company").is_some() && req["company"] != workspace::identity(&tx)? {return Err(invalid("wrong company"))}
        check_base(&tx,req)?;
        let at=sequence(&tx)?;
        let before=read(&tx)?;
        let effects=apply(&tx,ops,at+1)?;
        refresh(&tx,&effects,at+1)?;
        let after=read(&tx)?;
        tx.rollback().map_err(sql)?;
        Ok(json!({"at":at,"simulation":true,"effects":effects,"before":before,"after":after}))
    }
}
