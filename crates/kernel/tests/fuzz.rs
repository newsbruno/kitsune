//! Imperfect intelligence will send anything. Whatever arrives, the kernel must answer with
//! a value or a rejection: never a panic, and never a world that fails its own validation.
use medium_kernel::{World, apply_batch};
use serde_json::{Value as J, json};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[(self.next() % xs.len() as u64) as usize]
    }
}

const IDS: &[&str] = &["a", "b", "c", "g", "g.x", "p", "9bad", "", "a b"];
const OPS: &[&str] = &["+", "-", "*", "/", "mod", "pow", "min", "max", "sin", "sqrt", "round", "eq", "lt", "and", "not", "cat", "fmt", "list", "range", "len", "get", "sum", "join", "if", "map", "filter", "reduce", "var", "@", "time", "pointer", "pi", "nope", "twice", "set", "go", "do"];
const FIELDS: &[&str] = &["kind", "x", "y", "w", "h", "size", "color", "text", "value", "action", "label", "width", "points", "fill", "closed", "opacity", "in", "scale", "from", "to", "space", "drag", "edit", "of", "bogus"];
const KINDS: &[&str] = &["text", "rect", "ellipse", "line", "path", "state", "group", "link", "portal", "sprite"];

fn expr(r: &mut Rng, depth: u32) -> J {
    match r.next() % if depth > 4 { 6 } else { 10 } {
        0 => json!((r.next() % 2000) as f64 / 7.0 - 100.0),
        1 => json!(r.next() % 5),
        2 => json!(*r.pick(&["", "t", "acc", "x", "#81e5c3", "a", "origin", "red"])),
        3 => json!(r.next() % 2 == 0),
        4 => J::Null,
        5 => json!({"k": 1}),
        _ => {
            let n = r.next() % 5;
            let mut v = vec![json!(*r.pick(OPS))];
            for _ in 0..n {
                v.push(if r.next() % 4 == 0 { json!(*r.pick(IDS)) } else { expr(r, depth + 1) });
            }
            if r.next() % 9 == 0 { v.remove(0); }
            J::Array(v)
        }
    }
}

fn op(r: &mut Rng) -> J {
    let space = *r.pick(&["origin", "s", "nowhere"]);
    let id = *r.pick(IDS);
    match r.next() % 12 {
        0 => json!({"op": "space", "space": space}),
        1..=4 => {
            let mut node = serde_json::Map::new();
            node.insert("kind".into(), json!(*r.pick(KINDS)));
            for _ in 0..r.next() % 5 {
                node.insert(r.pick(FIELDS).to_string(), expr(r, 0));
            }
            json!({"op": "create", "space": space, "id": id, "node": node})
        }
        5 | 6 => json!({"op": "patch", "space": space, "id": id, "fields": {*r.pick(FIELDS): expr(r, 0)}}),
        7 => json!({"op": "delete", "space": space, "id": id, "tree": r.next() % 2 == 0}),
        8 => json!({"op": "activate", "space": space, "id": id, "pointer": expr(r, 3)}),
        9 => json!({"op": "register", "space": space, "id": expr(r, 4), "name": *r.pick(&["twice", "part", "sin"]), "description": "d", "params": [id]}),
        10 => json!({"op": "define", "name": *r.pick(&["twice", "part", "+"]), "description": "d", "params": ["x"], "body": expr(r, 0), "tests": expr(r, 3)}),
        _ => json!({"op": *r.pick(&["use", "restore", "grant", ""]), "space": space, "name": *r.pick(&["twice", "part"]), "id": id, "args": expr(r, 3)}),
    }
}

#[test]
fn random_batches_never_panic_and_never_corrupt() {
    let mut r = Rng(0x9E3779B97F4A7C15);
    let mut world = World::empty();
    let (mut accepted, mut rejected) = (0, 0);
    for _ in 0..30_000 {
        let batch: Vec<J> = (0..1 + r.next() % 3).map(|_| op(&mut r)).collect();
        match apply_batch(&world, &batch) {
            Ok((next, _)) => {
                next.validate().expect("an accepted world must validate as a whole");
                let again = World::from_json(serde_json::from_str(&next.to_json().to_string()).unwrap()).expect("round trip");
                assert!(again == next, "serialisation must round-trip");
                world = next;
                accepted += 1;
            }
            Err(e) => {
                assert!(!e.message.is_empty());
                rejected += 1;
            }
        }
        if world.spaces.values().map(|s| s.as_object().map_or(0, |m| m.len())).sum::<usize>() > 60 {
            world = World::empty();
        }
    }
    println!("fuzz: {accepted} batches accepted, {rejected} rejected");
    assert!(accepted > 300, "the generator should produce some valid batches (got {accepted})");
}
