//! A deliberately small proposal language for generated apps. Only the store builds the patch.
use super::*;
use medium_kernel::records::{invalid, name, only};

pub(super) fn referenced(v: &J, id: &str) -> bool {
    match v {
        J::Object(m) => m.values().any(|v| referenced(v, id)),
        J::Array(a) => (a.first().is_some_and(|k| k=="@") && a.get(1).is_some_and(|k| k==id))
            || a.iter().any(|v| referenced(v, id)),
        _ => false,
    }
}

fn line(value: &J, limit: usize) -> Result<&str, Reject> {
    value.as_str().map(str::trim)
        .filter(|s| !s.is_empty() && s.chars().count() <= limit && !s.chars().any(char::is_control))
        .ok_or_else(|| invalid(format!("Supply a single line of up to {limit} characters.")))
}

fn column(spec: &J, key: &str) -> Result<usize, Reject> {
    spec[key].as_u64().filter(|c| *c < 64).map(|c| c as usize)
        .ok_or_else(|| invalid("Choose a column from 0 to 63."))
}

// Only use local literal rows. The rule compares the same rounded value the owner sees.
fn display(request: &J, world: &World, space: &str) -> Result<J, Reject> {
    let label = line(&request["text"], 120)?;
    let (spec, sum) = match (request.get("count"), request.get("sum")) {
        (None, None) if request.get("rule").is_none() => return Ok(json!({"text":label})),
        (Some(count), None) => {
            only(count, &["source","column","equals"])?;
            (count, false)
        }
        (None, Some(total)) => {
            only(total, &["source","amount","column","equals"])?;
            (total, true)
        }
        _ => return Err(invalid("Choose exactly one count or sum for a rule.")),
    };
    let source = name(spec, "source")?;
    let state = world.space(space)?.get(source).ok_or_else(|| invalid("Unknown list"))?;
    if state["kind"] != "state" || state["value"].get(0) != Some(&json!("list")) ||
        state.get("source").is_some() || state.get("secret").is_some() {
        return Err(invalid("Choose a local list without a live binding or secret."));
    }
    let filter = if spec.get("column").is_some() || spec.get("equals").is_some() {
        let value = &spec["equals"];
        if !(value.is_boolean() || value.is_number() || value.as_str().is_some_and(|s| s.len() <= 128)) {
            return Err(invalid("Match a literal string, number or boolean."));
        }
        Some(column(spec, "column")?)
    } else { None };
    let amount = if sum { Some(column(spec, "amount")?) } else { None };
    for row in state["value"].as_array().unwrap().iter().skip(1) {
        if filter.is_none() && amount.is_none() { break }
        if row.get(0) != Some(&json!("list")) || filter.is_some_and(|i| row.get(i+1).is_none()) {
            return Err(invalid("The selected column is missing in a row."));
        }
        if amount.is_some_and(|i| !row[i+1].is_number()) {
            return Err(invalid("Each row needs a numeric amount. Check the amount column."));
        }
    }
    let mut rows = json!(["@",source,"value"]);
    if let Some(i) = filter {
        rows = json!(["filter",rows,"row",["eq",["get",["var","row"],i],spec["equals"]]]);
    }
    let metric = match amount {
        Some(i) => json!(["round",["sum",rows,"row",["get",["var","row"],i]],2]),
        None => json!(["len",rows]),
    };
    let formatted = |v:J| if sum { json!(["fmt",v,2]) } else { v };
    let Some(rule) = request.get("rule") else {
        return Ok(json!({"text":["cat",label," · ",formatted(metric)]}));
    };
    only(rule,&["at_least","above","below","open_above","open_below"])?;
    let threshold = rule["at_least"].as_f64().filter(|v| v.is_finite() &&
        if sum { (v*100.).round()/100. == *v } else { *v >= 0. && v.fract()==0. })
        .ok_or_else(||invalid("Use a whole count or a threshold with at most two decimal places."))?;
    let above = line(&rule["above"],64)?;
    let below = line(&rule["below"],64)?;
    let mut fields = json!({});
    let mut yes = above.to_owned();
    let mut no = below.to_owned();
    if rule.get("open_above").is_some() || rule.get("open_below").is_some() {
        let high = name(rule,"open_above")?;
        let low = name(rule,"open_below")?;
        for dest in [high,low] {
            if dest == space || dest == "origin" || !world.spaces.contains_key(dest) {
                return Err(invalid("Choose another existing app for each destination."));
            }
        }
        yes.push_str(&format!(" → {high}"));
        no.push_str(&format!(" → {low}"));
        fields["action"] = json!(["go",["if",["ge",metric,threshold],high,low]]);
    }
    // Bind the aggregate once per evaluation, even though the label uses it twice.
    let value = json!(["var","total"]);
    let caption = json!(["cat",label," · ",formatted(value.clone())," · ",
        ["if",["ge",value,threshold],yes,no]]);
    fields["text"] = json!(["get",["map",["list",metric],"total",caption],0]);
    Ok(fields)
}

impl Store {
    pub fn adapt(&self,request:&J)->Result<J,Reject>{
        let tx=rusqlite::Transaction::new_unchecked(&self.db,TransactionBehavior::Immediate).map_err(sql)?;
        self.record_actor(false)?;
        self.may("build")?;
        let author=name(request,"author")?;
        if author==HUMAN || author==extra::DATA{return Err(invalid("Use a builder name."))}
        let (rev,world)=self.read()?;
        let result=self.adapt_in(&tx,request,rev,&world)?;
        tx.commit().map_err(sql)?;
        Ok(result)
    }

    pub(super) fn adapt_in(&self,tx:&Connection,request:&J,rev:i64,world:&World)->Result<J,Reject>{
        let author=name(request,"author")?;
        if request["base"].as_i64()!=Some(rev){return Err(Reject::new("conflict","Read the latest revision before proposing a change."))}
        let reversal=request.get("undo").map(|n|n.as_i64().ok_or_else(||invalid("Expected an accepted proposal ID"))).transpose()?;
        let original=if let Some(id)=reversal{
            only(request,&["base","author","undo","preview"])?;
            let (ops,old):(String,String)=tx.query_row(
                "SELECT p.ops,a.previous_text FROM adaptation a JOIN proposal p ON a.proposal_id=p.id
                 WHERE p.id=?1 AND p.status='accepted' AND a.reversal_of IS NULL
                 AND NOT EXISTS(SELECT 1 FROM adaptation r JOIN proposal q ON r.proposal_id=q.id
                    WHERE r.reversal_of=p.id AND q.status='accepted')",[id],|r|Ok((r.get(0)?,r.get(1)?)))
                .optional().map_err(sql)?.ok_or_else(||invalid("No reversible change for this ID."))?;
            let ops:J=serde_json::from_str(&ops).map_err(|_|invalid("Unreadable proposal"))?;
            Some((ops[0].clone(),old))
        }else{
            only(request,&["base","author","space","id","text","count","sum","rule","preview"])?;
            None
        };
        let target=original.as_ref().map(|v|&v.0).unwrap_or(request);
        let space=name(target,"space")?;
        let id=name(target,"id")?;
        if space=="origin"{return Err(invalid("Select an app instead of the home screen."))}
        let nodes=world.space(space)?;
        let n=nodes.get(id).ok_or_else(||invalid("Unknown text target"))?;
        if n["kind"]!="text" || ["edit","secret"].iter().any(|f|n.get(*f).is_some())
            || nodes.values().any(|v|referenced(v,id)){
            return Err(invalid("Select an independent display label without actions or inputs."));
        }
        let before=&n["text"];
        let fields=if let Some((op,old))=&original{
            if before!=&op["fields"]["text"] || n.get("action")!=op["fields"].get("action"){return Err(invalid("This label has changed since approval."))}
            let mut restore=json!({"text":old});
            if n.get("action").is_some(){restore["action"]=J::Null;}
            restore
        }else{
            if n.get("action").is_some() || !before.is_string(){return Err(invalid("Keep computed labels intact. Choose a plain label."))}
            display(request,&world,space)?
        };
        if before==&fields["text"]{return Err(invalid("The label is already up to date."))}
        let ops=vec![json!({"op":"patch","space":space,"id":id,"fields":fields})];
        let (next,faults)=apply_batch(&world,&ops)?;
        if !faults.is_empty() || next.to_json().to_string().len()>MAX_WORLD_BYTES{
            return Err(invalid("The preview has faults or exceeds the world size limit."));
        }
        let rendered=|w:&World|->Result<String,Reject>{
            project(w.space(space)?,&w.library,0.)?.get(id,"text").map(|v|v.text()).ok_or_else(||invalid("Choose a single visible label."))
        };
        let mut result=json!({"base":rev,"space":space,"id":id,"before":rendered(&world)?,"after":rendered(&next)?});
        if let Some(rule)=request.get("rule"){result["rule"]=rule.clone();}
        match request.get("preview").and_then(J::as_bool){
            Some(true)=>return Ok(result),
            None if request.get("preview").is_some()=>return Err(invalid("preview must be a boolean")),
            _=>()
        }
        let verb=if reversal.is_some(){"Undo"}else if request.get("rule").is_some(){"Rule"}else if request.get("sum").is_some(){"Total"}else if request.get("count").is_some(){"Count"}else{"Edit"};
        let note=format!("{verb} {space}/{id}");
        tx.execute("INSERT INTO proposal(author,note,ops) VALUES(?,?,?)",params![author,note,json!(ops).to_string()]).map_err(sql)?;
        let pid=tx.last_insert_rowid();
        tx.execute("INSERT INTO adaptation(proposal_id,base,previous_text,reversal_of) VALUES(?,?,?,?)",
            params![pid,rev,before.as_str().unwrap_or_default(),reversal]).map_err(sql)?;
        touch(tx,author,&ops,&next,"waiting for approval")?;
        result["proposal"]=json!(pid);
        Ok(result)
    }
}
