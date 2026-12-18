//! Editing by intent: the person points at a part and says what it should do. A harness answers with
//! one typed decision (an instant action, or an AI worker) and the operations that make it so; the
//! engine checks them on a copy, presses the part to be sure it works, and holds the change as a
//! proposal the person accepts or rejects.
use crate::{BUILD_RULES, WORKER_RULES, db_path, open};
use medium_kernel::{Reject, apply_batch, describe_part};
use serde_json::{Value as J, json};

const SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["kind","explain","ops_json"],"properties":{
 "kind":{"type":"string","enum":["instant","worker"]},
 "explain":{"type":"string"},
 "ops_json":{"type":"string"}}}"#;

pub fn intend(space: &str, id: &str, sentence: &str) -> Result<J, Reject> {
    let mut store = open()?;
    let (_, w) = store.read()?;
    let nodes = w.space(space)?.clone();
    let node = nodes.get(id).cloned().ok_or_else(|| Reject::new("unknown_entity", format!("there is no \"{id}\" in \"{space}\"")))?;
    // a quick edit needs no agent: the small model reads it, the kernel has checked it on a copy
    if let Ok(q) = crate::quick::read(&w, space, id, sentence) {
        let (rev, _) = store.read()?;
        let done = store.commit(&json!({"base": rev, "author": "intent", "propose": true, "note": format!("{id}: {}", q.explain), "ops": q.ops}))?;
        store.record("intent", "proposed", space, &format!("{id}: {} · waiting for you", q.explain));
        return Ok(json!({"space": space, "id": id, "kind": "quick", "explain": q.explain, "operations": q.ops.len(), "proposal": done.proposal, "seconds": 0}));
    }
    let agent = medium_store::extra::which_agent().ok_or_else(|| Reject::new("no_agent", "neither codex nor claude is installed"))?;
    store.announce("intent", space, None, &format!("{id}: {}", sentence.chars().take(70).collect::<String>()))?;
    drop(store);

    // what the harness needs: the part, what holds it, what it sits next to, the data and the workers
    let mut chain = vec![];
    let mut at = node["in"].as_str().map(str::to_string);
    while let Some(g) = at.filter(|_| chain.len() < 6) {
        let Some(n) = nodes.get(&g) else { break };
        chain.push(json!({"id": g, "node": n}));
        at = n["in"].as_str().map(str::to_string);
    }
    let siblings: Vec<J> = nodes.iter().filter(|(k, n)| *k != id && n["in"] == node["in"] && !node["in"].is_null()).take(12).map(|(k, n)| json!({"id": k, "node": n})).collect();
    let inside: Vec<J> = nodes.iter().filter(|(_, n)| n["in"] == id).take(12).map(|(k, n)| json!({"id": k, "node": n})).collect();
    let states: Vec<String> = nodes.iter().filter(|(_, n)| n["kind"] == "state").take(40).map(|(k, n)| {
        let v = n["value"].to_string();
        format!("{k}{}{}: {}", n.get("shape").map_or(String::new(), |s| format!(" shape {s}")), n["label"].as_str().map_or(String::new(), |l| format!(" ({l})")), v.chars().take(160).collect::<String>())
    }).collect();
    let workers: Vec<J> = nodes.iter().filter(|(_, n)| n["kind"] == "worker").map(|(k, n)| json!({"id": k, "node": n})).collect();
    let base_prompt = format!("You change one part of a live application in the Computational Medium. You answer with one decision and the exact operations; you run no commands and change no files.\n\nThe person pointed at '{id}' in the space '{space}' and said: \"{sentence}\"\n\nThe part: {}\nWhat it is now: {}\nInside it: {}\nWhat holds it, nearest first: {}\nNext to it: {}\nStates in the space: {}\nAI workers in the space: {}\n\nDecide:\n- kind \"instant\" when plain actions can do it (set states, add or remove records, change the screen, toggle, filter, open a space). It then runs instantly with no model.\n- kind \"worker\" when it needs AI to write, answer, summarise, generate or build. Reuse a worker that fits, or create one ({{\"kind\": \"worker\", \"mode\": \"answer\", \"brief\": ..., \"into\": <state>, \"append\": true or false, \"returns\": <shape>}}) and run it from the action.\n\nops_json: a JSON array of operations in the space '{space}' only: create, patch or delete. To change what the part does, patch the action of the part itself, or of the group around it that has the action (a click on a text reaches the nearest group with an action). Create the states and workers it needs, and show the result somewhere if nothing shows it yet (a text or a list next to the part). Keep everything else as it is; do not restyle. explain: one short sentence for the person saying what it will do now.\n\nThe medium's vocabulary:\n{BUILD_RULES}\n\nAI workers: {WORKER_RULES}",
        node, describe_part(&nodes, id), J::Array(inside), J::Array(chain), J::Array(siblings), states.join(" | "), J::Array(workers));

    let dir = db_path().parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
    let schema = dir.join("intent.schema.json");
    std::fs::write(&schema, SCHEMA).map_err(|e| Reject::new("storage", e.to_string()))?;
    let mut repair = String::new();
    let started = std::time::Instant::now();
    for attempt in 0..2 {
        let log = dir.join(format!("intent-{}-{attempt}.log", std::process::id()));
        let prompt = format!("{base_prompt}{repair}");
        let mut child = medium_store::extra::command_judge(&agent, &prompt, &log, &schema, &[], false, None).and_then(|c|crate::scheduled(c,medium_store::scheduler::Kind::Interactive).ok()).ok_or_else(|| Reject::new("no_agent", "could not start the agent"))?;
        let mut read = 0u64;
        loop {
            let lines = medium_store::extra::tail_steps(&log, &mut read);
            if !lines.is_empty() {
                let mut s = open()?;
                lines.iter().filter(|l| !l.starts_with('{')).for_each(|l| s.record("intent", "says", space, l));
            }
            if !matches!(child.try_wait(),Ok(None)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        let Some(answer) = medium_store::extra::structured(&log) else {
            repair = "\n\n(Your previous attempt gave no answer in the required JSON. Answer in that JSON now.)".into();
            continue;
        };
        let ops: Vec<J> = match serde_json::from_str::<J>(answer["ops_json"].as_str().unwrap_or("")) {
            Ok(J::Array(o)) if !o.is_empty() => o,
            _ => {
                repair = "\n\n(Your previous ops_json was not a non-empty JSON array of operations. Answer again.)".into();
                continue;
            }
        };
        let outside: Vec<&J> = ops.iter().filter(|o| o["space"] != space || !matches!(o["op"].as_str(), Some("create" | "patch" | "delete"))).collect();
        if !outside.is_empty() {
            repair = format!("\n\n(Your previous operations were refused: every operation must be create, patch or delete in the space '{space}'. Answer again.)");
            continue;
        }
        // checked on a copy: it applies, and pressing the part afterwards works
        let (_, w) = open()?.read()?;
        let checked = apply_batch(&w, &ops).and_then(|(next, _)| {
            let nodes = next.space(space)?;
            let mut at = Some(id.to_string());
            while let Some(i) = at {
                let Some(n) = nodes.get(&i) else { break };
                if n.get("action").is_some_and(|a| a.is_array() && !matches!(a[0].as_str(), Some("go" | "choose"))) {
                    apply_batch(&next, &[json!({"op": "activate", "space": space, "id": i})]).map_err(|r| r.hint(format!("pressing {i} after the change failed")))?;
                    break;
                }
                at = n["in"].as_str().map(str::to_string);
            }
            Ok(())
        });
        if let Err(r) = checked {
            if attempt == 0 {
                repair = format!("\n\n(Your previous operations were refused by the engine: {}{}{}. Fix that and answer again.)", r.message, r.at.map_or(String::new(), |a| format!(" at {a}")), r.hint.map_or(String::new(), |h| format!(" ({h})")));
                continue;
            }
            return Err(r);
        }
        let explain = answer["explain"].as_str().unwrap_or("").chars().take(160).collect::<String>();
        let mut store = open()?;
        let (rev, _) = store.read()?;
        let done = store.commit(&json!({"base": rev, "author": "intent", "propose": true, "note": format!("{id}: {explain}"), "ops": ops}))?;
        store.record("intent", "proposed", space, &format!("{id}: {explain} · waiting for you"));
        return Ok(json!({"space": space, "id": id, "kind": answer["kind"], "explain": explain, "operations": ops.len(), "proposal": done.proposal, "seconds": started.elapsed().as_secs()}));
    }
    Err(Reject::new("no_answer", "the agent gave no usable change").hint("say it another way, or more concretely"))
}
