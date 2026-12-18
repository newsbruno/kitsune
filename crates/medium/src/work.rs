//! The runner: takes the requests workers make, does the work with an AI harness, and writes the result
//! back into the world. It runs in the background (`medium work`) while there is work, then exits.
use crate::{ON_BEHALF, crew, db_path, literal, open, stop_requested};
use medium_kernel::Reject;
use medium_store::work::{Config, WorkerRef, as_literal, pending, schema_of};
use serde_json::{Value as J, json};
use std::time::{Duration, Instant};

/// Jobs that may run at the same time; the rest wait their turn.
const MAX_JOBS: usize = 2;
/// Step lines kept on a worker.
const MAX_STEPS: usize = 12;

struct Running {
    job: i64,
    space: String,
    worker: String,
    task: tokio::task::Id,
}

fn alive(pid: u32) -> bool {
    std::process::Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

fn lock_path() -> std::path::PathBuf {
    db_path().with_extension("work.pid")
}

/// Is a runner already working on this world?
pub fn runner_alive() -> bool {
    std::fs::read_to_string(lock_path()).ok().and_then(|t| t.trim().parse::<u32>().ok()).is_some_and(alive)
}

/// Starts a runner in the background when there is allowed work and none is running.
pub fn ensure_runner() {
    let Ok(store) = open() else { return };
    let Ok((_, w)) = store.read() else { return };
    if runner_alive() || !pending(&store, &w).iter().any(|p| p.2 == Some(true)) {
        return;
    }
    let Ok(me) = std::env::current_exe() else { return };
    let log = std::fs::File::create(db_path().with_extension("work.log")).ok();
    let mut cmd = std::process::Command::new(me);
    cmd.arg("work").stdin(std::process::Stdio::null());
    if let Some(f) = log {
        if let Ok(f2) = f.try_clone() {
            cmd.stdout(f).stderr(f2);
        }
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let _ = cmd.spawn();
}

/// Runs until no worker has allowed work left. Requests waiting for the person's permission are marked
/// as waiting and left for a later runner.
pub fn work() -> Result<J, Reject> {
    // Serialize startup as well as execution. Two windows can notice the same
    // pending work before either has written its PID.
    let lease=std::fs::File::options().create(true).truncate(false).write(true)
        .open(db_path().with_extension("work.lock")).map_err(|e|Reject::new("storage",e.to_string()))?;
    if lease.try_lock().is_err() || runner_alive() {
        return Ok(json!({"runner": "already running"}));
    }
    std::fs::write(lock_path(), std::process::id().to_string()).map_err(|e| Reject::new("storage", e.to_string()))?;
    let limit=crate::deep::parallelism().min(MAX_JOBS);
    let result = tokio::runtime::Builder::new_current_thread().enable_time()
        .max_blocking_threads(limit).build().map_err(|e|Reject::new("runtime",e.to_string()))
        .and_then(|rt|rt.block_on(work_loop(limit)));
    let _ = std::fs::remove_file(lock_path());
    result
}

async fn work_loop(limit:usize) -> Result<J, Reject> {
    let mut tasks = tokio::task::JoinSet::new();
    let mut store = open()?;
    // jobs a crashed runner left open
    for (job, space, worker) in store.open_jobs() {
        store.end_job(job, "failed");
        store.clear_live(&space, &format!("{worker}."));
    }
    drop(store);
    let mut running: Vec<Running> = vec![];
    let mut done = 0;
    loop {
        let mut store = open()?;
        let (_, w) = store.read()?;
        // a stop asked of a worker with nothing running settles at once
        for wr in medium_store::work::workers(&w) {
            if wr.status == "stopping" && !running.iter().any(|r| r.space == wr.space && r.worker == wr.id) {
                finish(&wr.space, &wr.id, "stopped", None, "", "stopped before it started", None);
            }
        }
        for (wr, cfg, decided) in pending(&store, &w) {
            if running.iter().any(|r| r.space == wr.space && r.worker == wr.id) {
                continue;
            }
            match decided {
                Some(true) if running.len() < limit => {
                    let log = db_path().with_file_name(format!("worker-{}-{}-{}.log", wr.space, wr.id, wr.request.0));
                    let job = store.take_job(&wr.space, &wr.id, wr.request.0, &wr.request.1, "running", &log.display().to_string())?;
                    store.set_live(&wr.space, &format!("{}.status", wr.id), &json!("running"));
                    store.set_live(&wr.space, &format!("{}.steps", wr.id), &json!(["list", "starting"]));
                    store.record(&wr.id, "says", &wr.space, &format!("started: {}", wr.request.1.chars().take(80).collect::<String>()));
                    let (space, worker) = (wr.space.clone(), wr.id.clone());
                    let task=tasks.spawn(run_worker(wr,cfg,log)).id();
                    running.push(Running { job, space, worker, task });
                }
                Some(true) => {}
                Some(false) => {
                    store.take_job(&wr.space, &wr.id, wr.request.0, &wr.request.1, "refused", "")?;
                    finish(&wr.space, &wr.id, "failed", None, "", "the person did not allow this worker to run", None);
                }
                None => store.set_live(&wr.space, &format!("{}.status", wr.id), &json!("waiting")),
            }
        }
        let startable = pending(&store, &w).iter().any(|p| p.2.is_some());
        if running.is_empty() && !startable {
            return Ok(json!({"jobs": done}));
        }
        drop(store);
        // Wait for a completion or the next database check without holding a connection.
        if running.is_empty(){continue}
        if let Ok(Some(result))=tokio::time::timeout(Duration::from_millis(400),tasks.join_next_with_id()).await {
            let (id,failed)=match result{Ok((id,ok))=>(id,!ok),Err(e)=>(e.id(),true)};
            if let Some(index)=running.iter().position(|r|r.task==id){
                let r=running.swap_remove(index);
                let mut store=open()?;
                if failed {finish(&r.space,&r.worker,"failed",None,"","The worker stopped unexpectedly",None);}
                store.end_job(r.job,if failed {"failed"}else{"ended"});
                store.clear_live(&r.space,&format!("{}.",r.worker));
                done+=1;
            }
        }
    }
}

/// Writes a job's outcome as one revision: status, steps, output, error and the answer.
fn finish(space: &str, worker: &str, status: &str, steps: Option<&[String]>, output: &str, error: &str, answer: Option<(&str, J, bool)>) -> Option<String> {
    let mut store = open().ok()?;
    let (rev, w) = store.read().ok()?;
    let nodes = w.space(space).ok()?;
    let mut ops = vec![];
    let mut patch = |m: &str, v: J| {
        let id = format!("{worker}.{m}");
        if nodes.contains_key(&id) {
            ops.push(json!({"op": "patch", "space": space, "id": id, "fields": {"value": v}}));
        }
    };
    patch("status", json!(status));
    if let Some(s) = steps {
        patch("steps", J::Array(std::iter::once(json!("list")).chain(s.iter().map(|l| json!(l))).collect()));
    }
    patch("output", json!(output.chars().take(4000).collect::<String>()));
    patch("error", json!(error));
    if let Some((into, value, append)) = answer {
        if let Some(n) = nodes.get(into) {
            let v = if append {
                match &n["value"] {
                    J::Array(a) if a.first() == Some(&json!("list")) => {
                        let mut a = a.clone();
                        a.push(value);
                        J::Array(a)
                    }
                    other => json!(["append", other, value]),
                }
            } else {
                value
            };
            ops.push(json!({"op": "patch", "space": space, "id": into, "fields": {"value": v}}));
        }
    }
    // an answer that breaks the contract of its state is refused here, before it reaches the world
    let fit = medium_kernel::apply_batch(&w, &ops.iter().cloned().collect::<Vec<_>>()).ok().and_then(|(_, faults)| faults.into_iter().find(|f| f.message.starts_with(medium_kernel::CONTRACT)).map(|f| format!("{}: {}", f.at, f.message)));
    if let Some(m) = fit {
        return Some(m);
    }
    let r = store.commit(&json!({"base": rev, "author": worker, "ops": ops}));
    store.clear_live(space, &format!("{worker}."));
    if let Err(e) = r {
        store.record(worker, "refused", space, &e.message);
    }
    None
}

// Live progress is replaceable. The terminal result is written separately by finish().
type Progress = tokio::sync::watch::Sender<Vec<String>>;

fn publish(tx:&Progress,steps:&[String]){
    tx.send_if_modified(|previous|{
        if previous==steps {return false}
        previous.clear(); previous.extend_from_slice(steps);
        true
    });
}

async fn run_worker(wr:WorkerRef,cfg:Config,log:std::path::PathBuf)->bool{
    let (space,worker)=(wr.space.clone(),wr.id.clone());
    let (tx,mut rx)=tokio::sync::watch::channel(Vec::new());
    let job=tokio::task::spawn_blocking(move||job_thread(wr,cfg,log,tx));
    while rx.changed().await.is_ok(){
        let snapshot=rx.borrow_and_update().clone();
        set_steps(&space,&worker,&snapshot);
        // One live write per UI polling interval. Slow consumers only need the latest snapshot.
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    job.await.is_ok()
}

#[test]
fn progress_is_bounded_and_terminal_snapshot_is_delivered(){
    let (tx,mut rx)=tokio::sync::watch::channel(Vec::new());
    let mut steps=Vec::new();
    for i in 0..1000{
        push_step(&mut steps,format!("step {i}"));
        publish(&tx,&steps);
    }
    assert_eq!(rx.borrow_and_update().len(),MAX_STEPS);
    assert_eq!(rx.borrow().last().unwrap(),"step 999");
    publish(&tx,&steps);
    assert!(!rx.has_changed().unwrap());
    publish(&tx,&["done".into()]);
    drop(tx);
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
        rx.changed().await.unwrap();
        assert_eq!(rx.borrow_and_update()[0],"done");
        assert!(rx.changed().await.is_err());
    });
}

fn set_steps(space: &str, worker: &str, steps: &[String]) {
    if let Ok(mut s) = open() {
        s.set_live(space, &format!("{worker}.steps"), &J::Array(std::iter::once(json!("list")).chain(steps.iter().map(|l| json!(l))).collect()));
    }
}

fn push_step(steps: &mut Vec<String>, line: String) {
    if steps.last() != Some(&line) {
        steps.push(line);
    }
    if steps.len() > MAX_STEPS {
        steps.remove(0);
    }
}

fn job_thread(wr: WorkerRef, cfg: Config, log: std::path::PathBuf, progress:Progress) {
    ON_BEHALF.with(|b| *b.borrow_mut() = Some((wr.space.clone(), wr.id.clone())));
    let (space, worker, prompt) = (wr.space.as_str(), wr.id.as_str(), wr.request.1.as_str());
    let started = Instant::now();
    let mut steps: Vec<String> = vec![];
    if cfg.mode == "build" {
        // the medium's own builder, aimed at the worker's space; its lines become the worker's steps
        let target = cfg.target.clone();
        let mark = open().ok().and_then(|s| s.activity(1).last().map(|a| a.0)).unwrap_or(0);
        // Disconnect on unwind too. A failed builder must never leave its follower polling.
        let (finished,signal)=std::sync::mpsc::channel::<()>();
        let follower = {
            let (target,progress)=(target.clone(),progress.clone());
            std::thread::spawn(move || {
                let mut seen=mark;
                let mut steps=vec![];
                let mut complete=false;
                loop {
                    let Ok(s)=open() else {break};
                    for a in s.activity(40) {
                        if a.0<=seen {continue}
                        seen=a.0;
                        if a.4==target && matches!(a.3.as_str(),"says"|"built"|"refused"|"intent"){
                            push_step(&mut steps,format!("{}: {}",a.2,a.5));
                        }
                    }
                    drop(s);
                    if !steps.is_empty(){publish(&progress,&steps)}
                    if complete {break}
                    complete=!matches!(signal.recv_timeout(Duration::from_millis(350)),Err(std::sync::mpsc::RecvTimeoutError::Timeout));
                }
                steps
            })
        };
        let brief = if cfg.brief.trim().is_empty() { String::new() } else { format!("\n\n(Standing instructions for this builder: {})", cfg.brief) };
        let result = crew(&format!("{prompt}{brief}"), space, false, Some(&target));
        let secs = started.elapsed().as_secs();
        let stopped = stop_requested();
        drop(finished);
        steps = follower.join().unwrap_or_default();
        let (status, output, error) = match &result {
            _ if stopped => ("stopped", String::new(), "stopped by the person".to_string()),
            Ok(r) if r["mode"] == "edit" => ("done", format!("Changed {target} in {secs} s"), String::new()),
            Ok(r) => ("done", format!("Built {} in {secs} s", r["title"].as_str().unwrap_or(&target)), String::new()),
            Err(e) => ("failed", String::new(), e.message.clone()),
        };
        push_step(&mut steps, if status == "done" { output.clone() } else { error.clone() });
        let answer = cfg.into.as_deref().map(|i| (i, json!(output), false));
        finish(space, worker, status, Some(&steps), &output, &error, answer);
        return;
    }

    if cfg.mode == "folder" {
        folder_job(&wr, &cfg, &log, started,&progress);
        return;
    }

    // answer: one harness call with a typed answer, and one repair round if it does not fit
    let context = open().ok().and_then(|s| s.read().ok()).map(|(_, w)| {
        let nodes = w.space(space).cloned().unwrap_or_default();
        let states: Vec<String> = nodes.iter().filter(|(k, n)| n["kind"] == "state" && n.get("shape").is_some() && !k.contains('.') && *k != "screen" && !k.starts_with("ph_")).map(|(k, n)| format!("{k} ({}): {}", n["label"].as_str().unwrap_or(""), n["value"])).collect();
        let mut t = states.join("\n");
        t.truncate(8000);
        t
    }).unwrap_or_default();
    let schema = json!({"type": "object", "additionalProperties": false, "required": ["answer"], "properties": {"answer": schema_of(&cfg.returns)}});
    let schema_path = log.with_extension("schema.json");
    let _ = std::fs::write(&schema_path, schema.to_string());
    let mut repair = String::new();
    for attempt in 0..2 {
        let text = format!("You are '{worker}', an AI worker inside the application '{space}', which a person is using right now in the Computational Medium. You answer; you do not build anything, run no commands and change no files. Ignore AGENTS.md: it is for agents that build.\n\nYour standing instructions: {}\n\nThe application's data as it is now (records are positional lists in the order of their shape):\n{context}\n\nThe request: {prompt}{repair}\n\nAnswer with JSON matching the schema, the answer itself in \"answer\". Write the answer for the person, ready to show as it is.", cfg.brief);
        let log_n = if attempt == 0 { log.clone() } else { log.with_extension("repair.log") };
        let Some(mut child) = medium_store::extra::command_judge(&cfg.harness, &text, &log_n, &schema_path, &[], true, None).and_then(|c|crate::scheduled(c,medium_store::scheduler::Kind::Worker).ok()) else {
            finish(space, worker, "failed", Some(&steps), "", &format!("could not start {}", cfg.harness), None);
            return;
        };
        push_step(&mut steps, format!("{} is thinking", cfg.harness));
        publish(&progress,&steps);
        let mut read = 0u64;
        let mut beat = 0u32;
        let outcome = loop {
            // the final answer is JSON; it is shown where it lands, not as a step
            for line in medium_store::extra::tail_steps(&log_n, &mut read).into_iter().filter(|l| !l.starts_with('{')) {
                push_step(&mut steps, line);
            }
            publish(&progress,&steps);
            let status=child.try_wait();
            if status.is_err(){break "failed"}
            if let Ok(Some(s)) = status {
                break if s.success() { "ok" } else { "failed" };
            }
            beat += 1;
            if beat % 3 == 0 && stop_requested() {
                child.stop();
                break "stopped";
            }
            if child.elapsed().as_secs_f64() > cfg.timeout {
                child.stop();
                break "timeout";
            }
            std::thread::sleep(Duration::from_millis(300));
        };
        match outcome {
            "stopped" => {
                finish(space, worker, "stopped", Some(&steps), "", "stopped by the person", None);
                return;
            }
            "timeout" => {
                finish(space, worker, "failed", Some(&steps), "", &format!("took longer than {} s", cfg.timeout), None);
                return;
            }
            _ => {}
        }
        let Some(raw) = medium_store::extra::structured(&log_n).and_then(|j| j.get("answer").cloned()) else {
            if attempt == 0 {
                repair = "\n\n(Your previous attempt gave no answer in the required JSON. Answer in that JSON now.)".into();
                continue;
            }
            finish(space, worker, "failed", Some(&steps), "", &format!("{} gave no answer", cfg.harness), None);
            return;
        };
        let value = match (&raw, cfg.into.as_deref()) {
            _ if cfg.returns.is_array() => literal(&raw, &cfg.returns),
            (J::String(t), Some(into)) => answer_value(space, into, cfg.append, t),
            _ => as_literal(&raw),
        };
        let output = match &raw {
            J::String(s) => s.clone(),
            J::Object(m) => m.get("text").and_then(J::as_str).or_else(|| m.values().filter_map(J::as_str).max_by_key(|s| s.len())).map(str::to_string).unwrap_or_else(|| raw.to_string()),
            other => other.to_string(),
        };
        push_step(&mut steps, format!("answered in {} s", started.elapsed().as_secs()));
        let answer = cfg.into.as_deref().map(|i| (i, value, cfg.append));
        match finish(space, worker, "done", Some(&steps), &output, "", answer) {
            None => return,
            Some(misfit) if attempt == 0 => {
                push_step(&mut steps, format!("answer did not fit ({misfit}); asking again"));
                publish(&progress,&steps);
                repair = format!("\n\n(Your previous answer was refused because it did not fit the application's data: {misfit}. Answer again so that it fits.)");
            }
            Some(misfit) => {
                finish(space, worker, "failed", Some(&steps), &output, &format!("the answer did not fit: {misfit}"), None);
                return;
            }
        }
    }
}

/// The person's decision on a worker, as it is set up now.
pub fn allow(space: &str, worker: &str, allowed: bool) -> Result<J, Reject> {
    let mut store = open()?;
    let (_, w) = store.read()?;
    let wr = medium_store::work::workers(&w).into_iter().find(|x| x.space == space && x.id == worker).ok_or_else(|| Reject::new("unknown_entity", format!("there is no worker \"{worker}\" in \"{space}\"")))?;
    let c = medium_store::work::config(&w, &wr);
    store.decide_worker(space, worker, &c.harness, &c.mode, &c.target, allowed)?;
    drop(store);
    ensure_runner();
    if !allowed && !runner_alive() {
        // nobody will pick up the refusal otherwise
        let store = open()?;
        let (_, w) = store.read()?;
        if pending(&store, &w).iter().any(|p| p.0.space == space && p.0.id == worker) {
            drop(store);
            let _ = work();
        }
    }
    Ok(json!({"worker": worker, "space": space, "harness": c.harness, "mode": c.mode, "target": c.target, "allowed": allowed}))
}

/// Waits for a harness process, relaying its steps; stops it when the person asks or time runs out.
fn wait_child(child: &mut medium_store::scheduler::Agent, log: &std::path::Path, steps: &mut Vec<String>, space: &str, worker: &str, timeout: f64, folder: Option<&str>,progress:&Progress) -> &'static str {
    let mut read = 0u64;
    let mut beat = 0u32;
    let mut files = json!(["list"]);
    loop {
        if let (Some(f), true) = (folder, beat % 3 == 0) {
            let now = files_literal(log, f);
            if now != files {
                files = now;
                if let Ok(mut s) = open() {
                    s.set_live(space, &format!("{worker}.files"), &files);
                }
            }
        }
        let mut changed=false;
        for line in medium_store::extra::tail_steps(log, &mut read).into_iter().filter(|l| !l.starts_with('{')) {
            changed |= steps.last()!=Some(&line);
            push_step(steps, line);
        }
        if changed {publish(progress,steps);}
        let status=child.try_wait();
        if status.is_err(){return "failed"}
        if let Ok(Some(s)) = status {
            for line in medium_store::extra::tail_steps(log, &mut read).into_iter().filter(|l| !l.starts_with('{')) {
                push_step(steps, line);
            }
            return if s.success() { "ok" } else { "failed" };
        }
        beat += 1;
        if beat % 3 == 0 && stop_requested() {
            child.stop();
            return "stopped";
        }
        if child.elapsed().as_secs_f64() > timeout {
            child.stop();
            return "timeout";
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// The files a folder job changed, as the literal rows of its `files` member, paths relative to the folder.
fn files_literal(log: &std::path::Path, folder: &str) -> J {
    J::Array(std::iter::once(json!("list")).chain(medium_store::extra::files_changed(log).into_iter().map(|(p, k)| {
        let rel = p.strip_prefix(folder).map(|r| r.trim_start_matches('/').to_string()).unwrap_or(p);
        json!(["list", rel, k])
    })).collect())
}

/// A final message that came back as JSON though text was wanted: its text field, or the longest text in it.
fn plain_text(s: &str) -> String {
    match serde_json::from_str::<J>(s.trim()) {
        Ok(J::Object(m)) => m.get("text").or_else(|| m.get("answer")).or_else(|| m.get("summary")).and_then(J::as_str).or_else(|| m.values().filter_map(J::as_str).max_by_key(|t| t.len())).unwrap_or(s).to_string(),
        _ => s.to_string(),
    }
}

/// The declared shape of a state, if it has one.
fn shape_of(space: &str, id: &str) -> Option<J> {
    let (_, w) = open().ok()?.read().ok()?;
    w.space(space).ok()?.get(id)?.get("shape").cloned()
}

/// Text placed in a record: an answer in words for a list of messages. The id gets a fresh value, a
/// role-like field says it came from the assistant, and the text goes in the field that holds text.
pub fn text_as_row(text: &str, row: &J, n: usize) -> Option<J> {
    let fields = row.as_array().filter(|a| a.first() == Some(&json!("row")))?;
    let names: Vec<&str> = fields[1..].iter().filter_map(|f| f[0].as_str()).collect();
    let body = ["text", "body", "content", "message", "reply", "answer", "summary"].iter().find_map(|b| names.iter().position(|n| n == b)).or_else(|| fields[1..].iter().rposition(|f| f[1] == "text"))?;
    let mut out = vec![json!("list")];
    for (i, f) in fields[1..].iter().enumerate() {
        let name = f[0].as_str().unwrap_or("");
        out.push(match (name, &f[1]) {
            _ if i == body => json!(text),
            ("id", _) => json!(format!("a{}-{n}", std::process::id())),
            ("role" | "author" | "sender" | "from" | "who" | "kind" | "speaker", J::Array(o)) if o.first() == Some(&json!("one")) => o.iter().skip(1).find(|x| matches!(x.as_str(), Some("assistant" | "agent" | "ai" | "bot"))).cloned().unwrap_or_else(|| o[1].clone()),
            ("role" | "author" | "sender" | "from" | "who" | "kind" | "speaker", _) => json!("assistant"),
            (_, J::String(t)) if t == "number" => json!(0),
            (_, J::String(t)) if t == "bool" => json!(false),
            (_, J::Array(o)) if o.first() == Some(&json!("one")) => o[1].clone(),
            (_, J::Array(o)) if o.first() == Some(&json!("list")) => json!(["list"]),
            _ => json!(""),
        });
    }
    Some(J::Array(out))
}

/// A worker that works on files in a folder the person allowed, with the harness's own tools. With
/// thread keep, each run continues the same conversation.
fn folder_job(wr: &WorkerRef, cfg: &Config, log: &std::path::Path, started: Instant,progress:&Progress) {
    let (space, worker, prompt) = (wr.space.as_str(), wr.id.as_str(), wr.request.1.as_str());
    let mut steps: Vec<String> = vec![];
    let home = std::env::var("HOME").unwrap_or_default();
    let dir = std::path::Path::new(&cfg.folder);
    if cfg.folder.is_empty() {
        finish(space, worker, "failed", None, "", "choose a folder first", None);
        return;
    }
    if !dir.is_dir() || cfg.folder == "/" || cfg.folder == home {
        finish(space, worker, "failed", None, "", &format!("{} is not a folder this worker may use (it must exist, and not be / or your home folder itself)", cfg.folder), None);
        return;
    }
    let resume = if cfg.keep_thread { open().ok().and_then(|s| s.thread_of(space, worker, &cfg.harness)) } else { None };
    let schema_path = cfg.returns.is_array().then(|| {
        let p = log.with_extension("schema.json");
        let _ = std::fs::write(&p, json!({"type": "object", "additionalProperties": false, "required": ["answer"], "properties": {"answer": schema_of(&cfg.returns)}}).to_string());
        p
    });
    let text = if resume.is_some() {
        format!("{prompt}\n\n(When you finish, reply with a short summary for the person: what you did and what changed.)")
    } else {
        format!("You are '{worker}', a coding agent inside the application '{space}', which a person is using right now. You work in the folder {} with your own tools: read, search, edit and create files there and run commands in it. Stay inside that folder.\n\nYour standing instructions: {}\n\nThe request: {prompt}\n\nWhen you finish, reply with a short summary for the person: what you did and what changed.{}", cfg.folder, cfg.brief, if schema_path.is_some() { " Put the summary in the JSON's \"answer\"." } else { "" })
    };
    let run = medium_store::extra::Run { schema: schema_path.as_deref(), folder: Some(dir), resume: resume.as_deref() };
    let Some(mut child) = medium_store::extra::command_with(&cfg.harness, &text, log, &run).and_then(|c|crate::scheduled(c,medium_store::scheduler::Kind::Worker).ok()) else {
        finish(space, worker, "failed", None, "", &format!("could not start {}", cfg.harness), None);
        return;
    };
    push_step(&mut steps, if resume.is_some() { format!("{} continues the conversation", cfg.harness) } else { format!("{} is working in {}", cfg.harness, dir.file_name().and_then(|n| n.to_str()).unwrap_or(&cfg.folder)) });
    publish(&progress,&steps);
    let outcome = wait_child(&mut child, log, &mut steps, space, worker, cfg.timeout.max(600.0), Some(&cfg.folder),progress);
    let files = files_literal(log, &cfg.folder);
    if cfg.keep_thread {
        if let (Some(session), Ok(mut s)) = (medium_store::extra::session_of(log), open()) {
            s.set_thread(space, worker, &cfg.harness, &session);
        }
    }
    match outcome {
        "stopped" => {
            finish(space, worker, "stopped", Some(&steps), "", "stopped by the person", None);
            return;
        }
        "timeout" => {
            finish(space, worker, "failed", Some(&steps), "", &format!("took longer than {} s", cfg.timeout.max(600.0)), None);
            return;
        }
        _ => {}
    }
    let structured = schema_path.as_ref().and_then(|_| medium_store::extra::structured(log)).and_then(|j| j.get("answer").cloned());
    let output = match &structured {
        Some(J::String(t)) => t.clone(),
        Some(J::Object(m)) => m.get("text").and_then(J::as_str).or_else(|| m.values().filter_map(J::as_str).max_by_key(|s| s.len())).map(str::to_string).unwrap_or_default(),
        _ => plain_text(&medium_store::extra::final_text(log).unwrap_or_default()),
    };
    if outcome == "failed" && output.is_empty() {
        let last = steps.last().cloned().unwrap_or_default();
        finish(space, worker, "failed", Some(&steps), "", &format!("{} stopped with an error {last}", cfg.harness), None);
        return;
    }
    push_step(&mut steps, format!("finished in {} s", started.elapsed().as_secs()));
    let answer = cfg.into.as_deref().and_then(|into| {
        let value = match &structured {
            Some(raw) if cfg.returns.is_array() => literal(raw, &cfg.returns),
            _ => with_files(answer_value(space, into, cfg.append, &output), shape_of(space, into).and_then(|s| if cfg.append { s.get(1).cloned() } else { Some(s) }), &files),
        };
        Some((into, value, cfg.append))
    });
    if let Ok(mut s) = open() {
        if let Ok((rev, w)) = s.read() {
            if w.space(space).is_ok_and(|n| n.contains_key(&format!("{worker}.files"))) {
                let _ = s.commit(&json!({"base": rev, "author": worker, "ops": [{"op": "patch", "space": space, "id": format!("{worker}.files"), "fields": {"value": files}}]}));
            }
        }
    }
    if let Some(misfit) = finish(space, worker, "done", Some(&steps), &output, "", answer) {
        finish(space, worker, "done", Some(&steps), &output, &format!("the summary did not fit {}: {misfit}", cfg.into.as_deref().unwrap_or("")), None);
    }
}

/// A message record made from a folder job's summary also carries the files it changed, when the record
/// has a field for them (files, changes, changed_files...): paths for a list of text, rows for a list of rows.
fn with_files(record: J, shape: Option<J>, files: &J) -> J {
    let (Some(shape), J::Array(mut rec)) = (shape, record.clone()) else { return record };
    let Some(fields) = shape.as_array().filter(|a| a.first() == Some(&json!("row"))) else { return record };
    let rows: Vec<&J> = files.as_array().map(|a| a.iter().skip(1).collect()).unwrap_or_default();
    for (i, f) in fields[1..].iter().enumerate() {
        let name = f[0].as_str().unwrap_or("").to_lowercase();
        if !(name.contains("file") || name.contains("change")) || f[1].get(0) != Some(&json!("list")) || i + 1 >= rec.len() {
            continue;
        }
        let item = &f[1][1];
        let list: Vec<J> = rows.iter().map(|r| match item.get(0).and_then(J::as_str) {
            Some("row") => {
                // fields by name: the path, what happened to it, an id; anything else empty
                let kind = r[2].as_str().unwrap_or("edited");
                let words: &[&str] = match kind { "created" => &["add", "creat", "new"], "deleted" => &["del", "remov"], _ => &["mod", "edit", "chang", "updat"] };
                let mut out = vec![json!("list")];
                for (k, g) in item.as_array().unwrap()[1..].iter().enumerate() {
                    let n = g[0].as_str().unwrap_or("").to_lowercase();
                    out.push(match &g[1] {
                        J::Array(o) if o.first() == Some(&json!("one")) => o.iter().skip(1).find(|x| x.as_str().is_some_and(|x| words.iter().any(|w| x.to_lowercase().starts_with(w)))).cloned().unwrap_or_else(|| o[1].clone()),
                        J::String(t) if t == "text" && (n.contains("path") || n.contains("file") || n == "name") => r[1].clone(),
                        J::String(t) if t == "text" && (n.contains("kind") || n.contains("change") || n.contains("status") || n.contains("type") || n.contains("action")) => r[2].clone(),
                        J::String(t) if t == "text" && n == "id" => json!(format!("f{k}-{}", r[1].as_str().unwrap_or(""))),
                        J::String(t) if t == "number" => json!(0),
                        J::String(t) if t == "bool" => json!(false),
                        J::Array(o) if o.first() == Some(&json!("list")) => json!(["list"]),
                        _ => json!(""),
                    });
                }
                J::Array(out)
            }
            _ => r[1].clone(),
        }).collect();
        rec[i + 1] = J::Array(std::iter::once(json!("list")).chain(list).collect());
    }
    J::Array(rec)
}

/// A text answer as the value for `into`: as it is, or as a record when the state is a list of records.
fn answer_value(space: &str, into: &str, append: bool, text: &str) -> J {
    let item = shape_of(space, into).and_then(|s| if append { s.get(1).cloned() } else { Some(s) });
    let n = open().ok().and_then(|s| s.read().ok()).and_then(|(_, w)| w.space(space).ok()?.get(into)?["value"].as_array().map(Vec::len)).unwrap_or(0);
    item.as_ref().and_then(|r| text_as_row(text, r, n)).unwrap_or_else(|| json!(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_answers_become_message_records() {
        let row = json!(["row", ["id", "text"], ["role", ["one", "user", "assistant"]], ["text", "text"], ["at", "text"]]);
        let r = text_as_row("Done.", &row, 3).unwrap();
        assert_eq!(r[2], json!("assistant"));
        assert_eq!(r[3], json!("Done."));
        assert_eq!(r[4], json!(""));
        assert!(r[1].as_str().unwrap().ends_with("-3"));
        let other = json!(["row", ["id", "text"], ["who", "text"], ["body", "text"], ["files", "number"]]);
        let r = text_as_row("Hi", &other, 0).unwrap();
        assert_eq!((r[2].clone(), r[3].clone(), r[4].clone()), (json!("assistant"), json!("Hi"), json!(0)));
        assert!(text_as_row("x", &json!("text"), 0).is_none());
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;
    #[test]
    fn summaries_carry_their_files() {
        let shape = json!(["row", ["id", "text"], ["role", "text"], ["text", "text"], ["files", ["list", "text"]]]);
        let rec = text_as_row("Fixed it", &shape, 1).unwrap();
        let files = json!(["list", ["list", "stats.py", "edited"], ["list", "test_stats.py", "created"]]);
        assert_eq!(with_files(rec, Some(shape), &files)[4], json!(["list", "stats.py", "test_stats.py"]));
        let shape = json!(["row", ["id", "text"], ["text", "text"], ["changes", ["list", ["row", ["id", "text"], ["path", "text"], ["kind", ["one", "added", "modified", "deleted"]], ["diff", "text"]]]]]);
        let rec = text_as_row("x", &shape, 1).unwrap();
        assert_eq!(with_files(rec, Some(shape), &files)[3], json!(["list", ["list", "f0-stats.py", "stats.py", "modified", ""], ["list", "f0-test_stats.py", "test_stats.py", "added", ""]]));
    }
}
