//! The incremental engine against the full one. Whatever happens to a space, working out only what changed must give
//! exactly what working everything out from nothing gives: the same values, faults, layout, behaviour and refusals.
use medium_kernel::layout::{Estimate, Font, Measure};
use medium_kernel::{Ambient, Projection, Reject, World, apply_batch, live, project_in};
use serde_json::{Value as J, json};
use std::path::{Path, PathBuf};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// A measure unlike the estimate, as a window's fonts are.
struct Uneven;
impl Measure for Uneven {
    fn text(&self, text: &str, size: f64, font: Font, weight: f64, wrap: Option<f64>, breaking: bool) -> (f64, f64) {
        let (w, h) = Estimate.text(text, size, font, weight, wrap, breaking);
        (w * 0.93 + (text.len() % 3) as f64 * 0.25, h)
    }
    fn name(&self) -> Option<u64> {
        Some(u64::MAX)
    }
}

/// From nothing, as the reference does it.
fn whole<T>(work: impl FnOnce() -> T) -> T {
    live::rest(true);
    let out = work();
    live::rest(false);
    out
}

fn same(a: &Projection, b: &Projection, what: &str) {
    assert_eq!(a.ids, b.ids, "{what}: ids");
    for (e, id) in a.ids.iter().enumerate() {
        assert_eq!(a.rows[e], b.rows[e], "{what}: values of {id}");
        assert_eq!(a.layout[e], b.layout[e], "{what}: place of {id}");
        assert_eq!((a.parent[e], a.wrap[e], a.fit[e], a.most[e], a.edits[e], a.acts(e)), (b.parent[e], b.wrap[e], b.fit[e], b.most[e], b.edits[e], b.acts(e)), "{what}: {id}");
        assert_eq!(a.index.get(id), b.index.get(id), "{what}: index of {id}");
    }
    assert_eq!(a.faults, b.faults, "{what}: faults");
    assert_eq!(a.offsets, b.offsets, "{what}: scrolling");
    assert_eq!((a.uses_time, a.uses_pointer, a.uses_window), (b.uses_time, b.uses_pointer, b.uses_window), "{what}: what it follows");
}

/// JSON with every whole number written one way: 2.0 and 2 are the same number to the engine.
fn plain(j: &J) -> J {
    match j {
        J::Number(n) => n.as_f64().map_or(j.clone(), |x| json!(x)),
        J::Array(a) => a.iter().map(plain).collect(),
        J::Object(m) => J::Object(m.iter().map(|(k, v)| (k.clone(), plain(v))).collect()),
        _ => j.clone(),
    }
}

fn look(w: &World, space: &str, time: f64, amb: &Ambient, deep: bool, what: &str) {
    let nodes = w.space(space).unwrap();
    for (name, m) in [("estimate", &Estimate as &dyn Measure), ("uneven", &Uneven)] {
        let what = format!("{what} ({name})");
        let a = project_in(nodes, &w.library, time, m, amb);
        let b = whole(|| project_in(nodes, &w.library, time, m, amb));
        match (a, b) {
            (Ok(a), Ok(b)) => {
                same(&a, &b, &what);
                if deep {
                    for (e, id) in a.ids.iter().enumerate() {
                        assert_eq!(a.action(e).map(|x| plain(&x)), b.action(e).map(|x| plain(&x)), "{what}: action of {id}");
                        assert_eq!(a.node(id).map(|x| plain(&x)), b.node(id).map(|x| plain(&x)), "{what}: fields of {id}");
                    }
                }
            }
            (Err(a), Err(b)) => assert_eq!(a, b, "{what}"),
            (a, b) => panic!("{what}: {:?} against {:?}", a.map(|_| ()), b.map(|_| ())),
        }
    }
}

/// Something a person, an agent or a clock might do to a space.
fn step(r: &mut Rng, w: &World, space: &str) -> J {
    let nodes = w.space(space).unwrap();
    let p = project_in(nodes, &w.library, 0.0, &Estimate, &Ambient::default());
    let states: Vec<(&String, &J)> = nodes.iter().filter(|(_, n)| n.get("value").is_some()).collect();
    let mut acting: Vec<(String, &str)> = vec![];
    if let Ok(p) = &p {
        for id in p.ids.iter() {
            if let Some(n) = p.node(id) {
                acting.extend(["action", "drag", "tick", "edit"].iter().filter(|k| n.get(**k).is_some_and(J::is_array)).map(|k| (id.clone(), *k)));
            }
        }
    }
    let kind = r.below(10);
    if kind < 6 && !acting.is_empty() {
        let (id, how) = &acting[r.below(acting.len())];
        return match *how {
            "drag" => json!({"op": "activate", "space": space, "id": id, "pointer": [r.below(400), r.below(300)]}),
            "tick" => json!({"op": "activate", "space": space, "id": id, "tick": 0.05}),
            "edit" => json!({"op": "activate", "space": space, "id": id, "typed": (["", "hello", "42", "-0", "a, b"][r.below(5)])}),
            _ => json!({"op": "activate", "space": space, "id": id}),
        };
    }
    if kind < 9 && !states.is_empty() {
        let (id, n) = states[r.below(states.len())];
        let v = match &n["value"] {
            J::Number(x) => [json!(0), json!(1), json!(x.as_f64().unwrap_or(0.0) + 1.5), json!(-3), json!("word")][r.below(5)].clone(),
            J::String(_) => [json!(""), json!("other"), json!("a longer piece of text than before"), json!(7)][r.below(4)].clone(),
            J::Bool(b) => json!(!b),
            J::Array(a) if a.first() == Some(&json!("list")) => {
                let mut a = a.clone();
                let n = a.len() - 1;
                match r.below(6) {
                    0 if n > 0 => { a.remove(1 + r.below(n)); }
                    1 if n > 0 => { let x = a[1 + r.below(n)].clone(); a.push(x); }
                    2 if n > 1 => { let (i, j) = (1 + r.below(n), 1 + r.below(n)); a.swap(i, j); }
                    3 => a.truncate(1),
                    4 if n > 0 => { let i = 1 + r.below(n); a[i] = json!(0); }
                    _ => a.reverse_tail(),
                }
                J::Array(a)
            }
            other => other.clone(),
        };
        return json!({"op": "patch", "space": space, "id": id, "fields": {"value": v}});
    }
    let ids: Vec<&String> = nodes.keys().collect();
    let id = ids[r.below(ids.len())];
    match r.below(5) {
        0 => json!({"op": "patch", "space": space, "id": id, "fields": {"show": r.below(2) == 0}}),
        1 => json!({"op": "patch", "space": space, "id": id, "fields": {"w": r.below(300)}}),
        2 => json!({"op": "patch", "space": space, "id": id, "fields": {"text": ["cat", "n", r.below(9)]}}),
        3 => json!({"op": "patch", "space": space, "id": id, "fields": {"fill": (["red", "#102030", "blue"][r.below(3)])}}),
        _ => json!({"op": "delete", "space": space, "id": id, "tree": true}),
    }
}
trait Tail {
    fn reverse_tail(&mut self);
}
impl Tail for Vec<J> {
    fn reverse_tail(&mut self) {
        self[1..].reverse();
    }
}

fn outcome(r: Result<(World, Vec<medium_kernel::FaultNote>), Reject>) -> Result<(J, Vec<medium_kernel::FaultNote>), Reject> {
    r.map(|(w, f)| (plain(&w.to_json()), f))
}

/// Uses every space of a world for a while, in both engines.
fn walk(name: &str, start: &World, seed: u64, steps: usize) {
    let mut r = Rng(seed | 1);
    for space in start.spaces.keys() {
        let mut w = start.clone();
        look(&w, space, 0.0, &Ambient::default(), true, &format!("{name}/{space} at first"));
        let mut did = vec![];
        for n in 0..steps {
            if w.space(space).unwrap().is_empty() {
                break;
            }
            let op = step(&mut r, &w, space);
            did.push(op.clone());
            let what = format!("{name}/{space} after {}", J::Array(did[did.len().saturating_sub(3)..].to_vec()));
            let a = apply_batch(&w, std::slice::from_ref(&op));
            let b = whole(|| apply_batch(&w, std::slice::from_ref(&op)));
            if let Ok((next, _)) = &a {
                w = next.clone();
            }
            assert_eq!(outcome(a), outcome(b), "{what}");
            let ids: Vec<String> = w.space(space).unwrap().keys().cloned().collect();
            let who = |r: &mut Rng| (r.below(3) == 0 && !ids.is_empty()).then(|| { let id = ids[r.below(ids.len())].clone(); if r.below(2) == 0 { format!("{id}.{}", r.below(4)) } else { id } });
            let amb = Ambient { window: [[900.0, 540.0], [1256.0, 700.0], [420.0, 800.0]][r.below(3)], hover: who(&mut r), pressed: who(&mut r), focus: who(&mut r) };
            look(&w, space, r.below(3) as f64 * 0.7, &amb, n % 8 == 0, &what);
        }
    }
}

fn worlds(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            worlds(&p, out);
        } else if p.to_string_lossy().ends_with("world.json") {
            out.push(p);
        }
    }
}
fn world_in(path: &Path) -> Option<World> {
    World::from_json(serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?).ok().filter(|w| w.validate().is_ok())
}

/// Every application in the repository: the starters, and what agents built in the recorded trials. With
/// MEDIUM_WORLDS naming a folder of `*world.json` files, those too.
#[test]
fn real_applications_come_out_the_same_both_ways() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<PathBuf> = ["worlds/initial.json", "worlds/demonstrations.json", "worlds/company.json"].iter().map(|f| root.join(f)).collect();
    worlds(&root.join("evals/results"), &mut files);
    if let Ok(more) = std::env::var("MEDIUM_WORLDS") {
        worlds(Path::new(&more), &mut files);
    }
    files.sort();
    let steps = std::env::var("MEDIUM_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(if cfg!(debug_assertions) { 4 } else { 12 });
    let mut seen = 0;
    for f in &files {
        if let Some(w) = world_in(f) {
            walk(&f.file_name().unwrap().to_string_lossy(), &w, 0x9E37_79B9 + seen, steps);
            seen += 1;
        }
    }
    let (here, left) = live::answers();
    println!("{seen} worlds; {here} projections worked out incrementally, {left} left to the full way");
    assert!(seen > 10);
    assert!(here > left * 3, "the incremental engine should answer for most spaces: {here} against {left}");
}

/// Fewer rounds without optimisation, where each takes many times longer.
fn rounds(n: usize) -> usize {
    if cfg!(debug_assertions) { n / 6 } else { n }
}

fn built(ops: J) -> World {
    let (mut w, _) = apply_batch(&World::empty(), &[json!({"op": "space", "space": "s"})]).unwrap();
    w.library = world_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../worlds/initial.json")).unwrap().library;
    apply_batch(&w, ops.as_array().unwrap()).map_err(|e| format!("{e:?}")).unwrap().0
}

/// Lists in lists, members naming members, items of an outer group, hover, focus, scrolling and popovers, all in one.
#[test]
fn repeated_groups_inside_repeated_groups_come_out_the_same() {
    let make = |id: &str, node: J| json!({"op": "create", "space": "s", "id": id, "node": node});
    let w = built(json!([
        make("boards", json!({"kind": "state", "value": ["list", ["list", "Open", ["list", ["list", "a", 3], ["list", "b", 0]]], ["list", "Done", ["list"]], ["list", "Late", ["list", ["list", "c", 5]]]], "shape": ["list", ["row", ["name", "text"], ["cards", ["list", ["row", ["title", "text"], ["n", "number"]]]]]]})),
        make("pick", json!({"kind": "state", "value": "a"})),
        make("menu", json!({"kind": "state", "value": false})),
        make("half", json!({"kind": "state", "value": ["/", 10, ["@", "n", "value"]]})),
        make("n", json!({"kind": "state", "value": 2})),
        make("page", json!({"kind": "group", "layout": "row", "gap": 10, "pad": 8, "w": ["window", "w"], "h": ["window", "h"]})),
        make("note", json!({"kind": "text", "in": "col", "text": ["cat", ["index"], ": ", ["get", ["item"], 0], " ", ["@", "half", "value"]], "size": 12})),
        make("col", json!({"kind": "group", "in": "page", "each": ["@", "boards", "value"], "layout": "column", "gap": 4, "grow": 1, "scroll": ["eq", ["mod", ["index"], 2], 0], "h": 120, "fill": ["if", ["hover"], "#223344", ["surface"]]})),
        make("count", json!({"kind": "state", "in": "col", "value": ["len", ["get", ["item"], 1]]})),
        make("card", json!({"kind": "group", "in": "col", "each": ["get", ["item"], 1], "layout": "row", "gap": 4, "pad": 3, "show": ["gt", ["get", ["item"], 1], ["-", ["index", "col"], 1]], "action": ["do", ["set", "pick", ["get", ["item"], 0]], ["set", "n", ["+", ["index"], ["index", "col"]]]]})),
        make("title", json!({"kind": "text", "in": "card", "text": ["cat", ["get", ["item"], 0], "/", ["get", ["item", "col"], 0], "/", ["@", "count", "value"], ["if", ["eq", ["@", "pick", "value"], ["get", ["item"], 0]], " *", ""]], "grow": 1, "lines": 1})),
        make("tone", json!({"kind": "state", "in": "card", "value": "#445566"})),
        make("dot", json!({"kind": "ellipse", "in": "card", "w": 8, "h": 8, "color": ["@", "tone", "value"], "opacity": ["if", ["@", "menu", "value"], 1, 0.5]})),
        make("wire", json!({"kind": "link", "in": "card", "from": "title", "to": "dot", "color": ["ink3"]})),
        make("ask", json!({"kind": "group", "in": "page", "layout": "row", "pad": 6, "w": 160, "fill": ["if", ["focus"], "#303030", "#202020"]})),
        make("typed", json!({"kind": "text", "in": "ask", "text": ["@", "pick", "value"], "edit": "pick"})),
        make("more", json!({"kind": "group", "over": "ask", "layout": "column", "show": ["@", "menu", "value"], "fill": ["raised"], "side": "below"})),
        make("one", json!({"kind": "text", "in": "more", "text": "first", "action": ["set", "menu", false]})),
        make("open", json!({"kind": "rect", "in": "page", "w": 20, "h": 20, "action": ["set", "menu", ["not", ["@", "menu", "value"]]]})),
        make("grow", json!({"kind": "rect", "in": "page", "w": 20, "h": 20, "action": ["set", "boards", ["append", ["@", "boards", "value"], ["list", ["cat", "n", ["len", ["@", "boards", "value"]]], ["list", ["list", "x", 9]]]]]})),
        make("cut", json!({"kind": "text", "in": "card", "text": "x", "action": ["set", "boards", ["put", ["@", "boards", "value"], ["index", "col"], ["list", ["get", ["item", "col"], 0], ["remove", ["get", ["item", "col"], 1], ["index"]]]]]}))
    ]));
    for seed in 1..1 + rounds(40) as u64 {
        walk("nested", &w, seed * 7919, 40);
    }
    let (here, left) = live::answers();
    assert!(here > left, "{here} worked out incrementally, {left} not");
}

/// The table of the engine's benchmark: a thousand rows, then rows taken, swapped, added and cleared.
#[test]
fn a_thousand_rows_come_out_the_same() {
    let make: J = serde_json::from_str(include_str!("../../../evals/table/space.json")).unwrap();
    let mut w = built(json!([{"op": "space", "space": "t"}]));
    w = apply_batch(&w, make["ops"].as_array().unwrap()).unwrap().0;
    let amb = Ambient { window: [1256.0, 600.0], ..Ambient::default() };
    // a group made with nothing to repeat is checked as if it had an item, the full way
    let before = live::answers().1;
    for id in ["run", "lab.4", "lab.1", "swaprows", "update", "del.3", "add", "run", "clear", "run"] {
        let op = json!({"op": "activate", "space": "bench", "id": id});
        let a = apply_batch(&w, std::slice::from_ref(&op)).unwrap();
        let b = whole(|| apply_batch(&w, std::slice::from_ref(&op))).unwrap();
        assert!(a == b, "{id}");
        w = a.0;
        look(&w, "bench", 0.0, &amb, false, id);
    }
    assert_eq!(live::answers().1, before, "all of it incrementally");
}

/// Spaces put together at random, right and wrong: both engines must accept the same ones and refuse the rest with the
/// same words.
#[test]
fn spaces_made_at_random_come_out_the_same() {
    const IDS: &[&str] = &["a", "b", "c", "g", "h", "g.x", "a.0", "g.1", "theme.ink"];
    fn expr(r: &mut Rng, depth: u32) -> J {
        match r.below(if depth > 3 { 7 } else { 16 }) {
            0 => json!(r.below(5)),
            1 => json!(["", "t", "#81e5c3", "blue", "a"][r.below(5)]),
            2 => json!(r.below(2) == 0),
            3 => json!(["item"]),
            4 => json!(["index"]),
            5 => json!([(["item", "index"][r.below(2)]), IDS[r.below(6)]]),
            6 => json!(["list", r.below(9), ["list", 1, 2], "z"]),
            7 | 8 => json!(["@", IDS[r.below(IDS.len())], (["value", "x", "w", "text", "in", "b"][r.below(6)])]),
            9 => json!(["get", expr(r, depth + 1), r.below(3)]),
            10 => json!(["cat", expr(r, depth + 1), expr(r, depth + 1)]),
            11 => json!(["range", 0, r.below(4)]),
            12 => json!(["if", expr(r, depth + 1), expr(r, depth + 1), expr(r, depth + 1)]),
            13 => json!(["+", expr(r, depth + 1), r.below(7)]),
            14 => [json!(["hover"]), json!(["time"]), json!(["window", "w"]), json!(["ink"])][r.below(4)].clone(),
            _ => json!(["map", expr(r, depth + 1), "t", ["var", "t"]]),
        }
    }
    let mut r = Rng(0xD1B5_4A32_D192_ED03);
    let base = built(json!([{"op": "space", "space": "t"}]));
    let (mut right, mut wrong) = (0, 0);
    for _ in 0..rounds(3000) {
        let mut w = base.clone();
        for _ in 0..4 + r.below(12) {
            let id = IDS[r.below(IDS.len())];
            let kind = ["text", "rect", "state", "group", "group", "group", "link"][r.below(7)];
            let mut n = json!({"kind": kind});
            if r.below(2) == 0 { n["in"] = json!(["g", "h"][r.below(2)]); }
            match kind {
                "group" => {
                    if r.below(2) == 0 { n["each"] = [json!(["range", 0, 3]), json!(["@", "a", "value"]), json!(["item"]), expr(&mut r, 2)][r.below(4)].clone(); }
                    if r.below(2) == 0 { n["layout"] = json!(["row", "column", "grid"][r.below(3)]); }
                    if r.below(5) == 0 { n["over"] = json!(IDS[r.below(5)]); }
                }
                "state" => n["value"] = if r.below(2) == 0 { json!(["list", ["list", 1, 2], ["list", "q"]]) } else { expr(&mut r, 1) },
                "text" => n["text"] = expr(&mut r, 1),
                "link" => { n["from"] = json!(IDS[r.below(4)]); n["to"] = json!(IDS[r.below(4)]); }
                _ => { n["w"] = expr(&mut r, 2); n["h"] = json!(5); }
            }
            match r.below(8) {
                0 => n["action"] = json!(["set", IDS[r.below(IDS.len())], expr(&mut r, 1)]),
                1 => n["edit"] = json!(IDS[r.below(IDS.len())]),
                2 => n["fill"] = expr(&mut r, 3),
                3 => n["show"] = expr(&mut r, 3),
                4 => n["shape"] = json!(["list", "number"]),
                _ => {}
            }
            let nodes = w.spaces["s"].as_object_mut().unwrap();
            let before = nodes.clone();
            nodes.insert(id.into(), n);
            // mostly keep what is right, so that spaces grow; now and then leave the mistake in
            let good = whole(|| w.validate());
            assert_eq!(w.validate(), good, "{}", w.spaces["s"]);
            if good.is_err() {
                wrong += 1;
                if r.below(12) > 0 {
                    w.spaces["s"] = J::Object(before);
                }
            }
        }
        let good = whole(|| w.validate());
        let mine = w.validate();
        assert_eq!(mine, good, "{}", w.spaces["s"]);
        if good.is_ok() { right += 1 } else { wrong += 1 }
        walk("random", &World { spaces: [("s".to_string(), w.spaces["s"].clone()), ("origin".to_string(), json!({}))].into_iter().collect(), library: w.library }, r.next(), if good.is_ok() { 10 } else { 0 });
    }
    let (here, left) = live::answers();
    println!("{right} right, {wrong} wrong; {here} incrementally, {left} not");
    assert!(right > rounds(1200) && wrong > rounds(1200));
}
