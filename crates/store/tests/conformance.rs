//! Runs spec/conformance/*.json (see spec/README.md) against the Rust kernel and store.
use medium_kernel::{project, svg};
use medium_store::Store;
use serde_json::{Value as J, json};
use std::collections::HashMap;
use std::path::PathBuf;

fn spec() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec")
}

fn same(a: &J, b: &J) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
        _ => a == b,
    }
}

fn sub(v: &J, names: &HashMap<String, J>) -> J {
    match v {
        J::String(s) if s.starts_with('$') && names.contains_key(&s[1..]) => names[&s[1..]].clone(),
        J::Array(a) => J::Array(a.iter().map(|x| sub(x, names)).collect()),
        J::Object(o) => J::Object(o.iter().map(|(k, x)| (k.clone(), sub(x, names))).collect()),
        other => other.clone(),
    }
}

fn resolved(store: &Store, at: &J) -> J {
    let (_, w) = store.read().unwrap();
    let p = project(w.space(at["space"].as_str().unwrap()).unwrap(), &w.library, 0.0).unwrap();
    p.resolved(at["id"].as_str().unwrap()).unwrap()[at["field"].as_str().unwrap()].clone()
}

fn run_case(case: &J, fixture: &str) -> Result<(), String> {
    let mut store = Store::memory(Some(fixture)).map_err(|e| e.message)?;
    let mut names: HashMap<String, J> = HashMap::new();
    for (n, s) in case["steps"].as_array().unwrap().iter().enumerate() {
        if s["legacy_only"] == true {
            continue;
        }
        let fail = |m: String| Err(format!("{} step {n}: {m}", case["name"].as_str().unwrap()));
        let before = store.read().unwrap();
        let attempt = |store: &mut Store, request: Result<J, String>, fails: bool| -> Result<(), String> {
            let outcome = request.and_then(|r| store.commit(&r).map_err(|e| e.to_json().to_string()));
            match (outcome, fails) {
                (Ok(_), true) => Err("expected rejection, but it was committed".into()),
                (Err(e), false) => Err(format!("expected success, got {e}")),
                (Err(_), true) if store.read().unwrap() != before => Err("a rejected batch changed the world".into()),
                _ => Ok(()),
            }
        };
        if let Some(ops) = s.get("apply") {
            let base = s.get("base").map_or(json!(before.0), |b| sub(b, &names));
            let r = attempt(&mut store, Ok(json!({ "base": base, "author": "spec", "ops": sub(ops, &names) })), s["fails"] == true);
            if let Err(m) = r { return fail(m) }
        } else if let Some(raw) = s.get("apply_raw") {
            let text = raw.as_str().unwrap().replace("$BASE", &before.0.to_string());
            let r = attempt(&mut store, serde_json::from_str::<J>(&text).map_err(|e| e.to_string()), true);
            if let Err(m) = r { return fail(m) }
        } else if let Some(name) = s.get("mark") {
            names.insert(name.as_str().unwrap().into(), json!(store.head().unwrap()));
        } else if let Some(name) = s.get("capture") {
            names.insert(name.as_str().unwrap().into(), resolved(&store, s));
        } else if let Some(at) = s.get("expect") {
            let got = resolved(&store, at);
            if let Some(want) = s.get("equals") {
                let want = sub(want, &names);
                if !same(&got, &want) { return fail(format!("got {got}, want {want}")) }
            }
            if let Some(name) = s.get("differs_from") {
                if same(&got, &names[name.as_str().unwrap()]) { return fail(format!("still {got}")) }
            }
        } else if let Some(at) = s.get("expect_box") {
            // geometry after layout, with estimated text sizes so the answer is the same on every machine
            let (_, w) = store.read().unwrap();
            let p = project(w.space(at["space"].as_str().unwrap()).unwrap(), &w.library, 0.0).unwrap();
            let b = p.index.get(at["id"].as_str().unwrap()).and_then(|&e| p.bounds(e)).unwrap_or([f64::NAN; 4]);
            let got = [b[0], b[1], b[2] - b[0], b[3] - b[1]];
            let want: Vec<f64> = s["equals"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            if got.iter().zip(&want).any(|(g, w)| (g - w).abs() > 0.01) { return fail(format!("box is {got:?}, want {want:?}")) }
        } else if let Some(space) = s.get("expect_ids") {
            let w = store.read().unwrap().1;
            let nodes = w.space(space.as_str().unwrap()).unwrap();
            let has = |k: &str| s.get(k).and_then(J::as_array).cloned().unwrap_or_default();
            if !has("has").iter().all(|i| nodes.contains_key(i.as_str().unwrap())) || has("lacks").iter().any(|i| nodes.contains_key(i.as_str().unwrap())) {
                return fail("entity ids do not match".into());
            }
        } else if let Some(e) = s.get("expect_spaces") {
            let w = store.read().unwrap().1;
            let list = |k: &str| e.get(k).and_then(J::as_array).cloned().unwrap_or_default();
            if !list("has").iter().all(|i| w.spaces.contains_key(i.as_str().unwrap())) || list("lacks").iter().any(|i| w.spaces.contains_key(i.as_str().unwrap())) {
                return fail("spaces do not match".into());
            }
        } else if let Some(e) = s.get("expect_library") {
            let w = store.read().unwrap().1;
            for (k, v) in e.as_object().unwrap() {
                if w.library.get(k).map(|c| &c["version"]) != Some(v) { return fail(format!("capability {k} version")) }
            }
        } else if let Some(space) = s.get("export") {
            let w = store.read().unwrap().1;
            let out = svg::export(&project(w.space(space.as_str().unwrap()).unwrap(), &w.library, 0.0).unwrap());
            if !out.contains(s["contains"].as_str().unwrap()) { return fail("export lacks expected text".into()) }
        } else {
            return fail(format!("unknown step {s}"));
        }
    }
    Ok(())
}

#[test]
fn conformance() {
    let fixture = std::fs::read_to_string(spec().join("fixtures/prototype-world.json")).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(spec().join("conformance")).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    let (mut total, mut failures) = (0, vec![]);
    for f in files {
        let cases: J = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        for case in cases.as_array().unwrap() {
            total += 1;
            if let Err(m) = run_case(case, &fixture) {
                failures.push(format!("{}: {m}", f.file_name().unwrap().to_string_lossy()));
            }
        }
    }
    println!("{}/{total} conformance cases pass on the Rust kernel", total - failures.len());
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
