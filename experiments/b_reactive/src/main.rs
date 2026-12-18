//! Experiment B: how should a change propagate?
//!   full        — re-evaluate every field in dependency order (what the prototype does)
//!   incremental — reverse-dependency index; re-evaluate only what can change, stop where values do not change
//! Also settles the error policy: cycles are found statically; runtime faults are values.
use std::collections::BinaryHeap;
use std::cmp::Reverse;
use std::time::Instant;

#[derive(Clone)]
enum Expr { Num(f64), Ref(usize), Add(Box<Expr>, Box<Expr>), Mul(Box<Expr>, Box<Expr>), Div(Box<Expr>, Box<Expr>), Sin(Box<Expr>), Min(Box<Expr>, Box<Expr>), If(Box<Expr>, Box<Expr>, Box<Expr>) }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Val { Num(f64), Err(&'static str) }
use Expr::*;
fn b(e: Expr) -> Box<Expr> { Box::new(e) }

fn refs(e: &Expr, out: &mut Vec<usize>) {
    match e {
        Num(_) => {}
        Ref(i) => out.push(*i),
        Sin(a) => refs(a, out),
        Add(a, c) | Mul(a, c) | Div(a, c) | Min(a, c) => { refs(a, out); refs(c, out) }
        If(a, c, d) => { refs(a, out); refs(c, out); refs(d, out) }
    }
}
fn eval(e: &Expr, vals: &[Val]) -> Val {
    let num = |e: &Expr| eval(e, vals);
    let bin = |a: &Expr, c: &Expr, f: fn(f64, f64) -> Val| match (num(a), num(c)) { (Val::Num(x), Val::Num(y)) => f(x, y), (Val::Err(m), _) | (_, Val::Err(m)) => Val::Err(m) };
    match e {
        Num(x) => Val::Num(*x),
        Ref(i) => vals[*i],
        Add(a, c) => bin(a, c, |x, y| Val::Num(x + y)),
        Mul(a, c) => bin(a, c, |x, y| Val::Num(x * y)),
        Min(a, c) => bin(a, c, |x, y| Val::Num(x.min(y))),
        Div(a, c) => bin(a, c, |x, y| if y == 0.0 { Val::Err("division by zero") } else { Val::Num(x / y) }),
        Sin(a) => match num(a) { Val::Num(x) => Val::Num(x.sin()), e => e },
        // lazy: only the chosen branch is evaluated, so a guarded fault never surfaces
        If(c, t, f) => match num(c) { Val::Num(x) => if x != 0.0 { num(t) } else { num(f) }, e => e },
    }
}

struct World { exprs: Vec<Expr>, vals: Vec<Val>, rdeps: Vec<Vec<usize>>, rank: Vec<u32>, order: Vec<usize> }
impl World {
    /// Kahn's algorithm. Err lists the fields on or behind a cycle.
    fn build(exprs: Vec<Expr>) -> Result<World, Vec<usize>> {
        let n = exprs.len();
        let (mut rdeps, mut indeg) = (vec![vec![]; n], vec![0u32; n]);
        let mut tmp = vec![];
        for (i, e) in exprs.iter().enumerate() {
            tmp.clear(); refs(e, &mut tmp); tmp.sort_unstable(); tmp.dedup();
            indeg[i] = tmp.len() as u32;
            for &d in &tmp { rdeps[d].push(i) }
        }
        let mut order: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
        let mut head = 0;
        while head < order.len() {
            let i = order[head]; head += 1;
            for &r in &rdeps[i] { indeg[r] -= 1; if indeg[r] == 0 { order.push(r) } }
        }
        if order.len() != n { return Err((0..n).filter(|&i| indeg[i] > 0).collect()) }
        let mut rank = vec![0u32; n];
        for (k, &i) in order.iter().enumerate() { rank[i] = k as u32 }
        let mut w = World { exprs, vals: vec![Val::Num(0.0); n], rdeps, rank, order };
        w.full();
        Ok(w)
    }
    fn full(&mut self) -> usize {
        for k in 0..self.order.len() { let i = self.order[k]; self.vals[i] = eval(&self.exprs[i], &self.vals) }
        self.order.len()
    }
    /// Set a literal and propagate. Returns how many fields were re-evaluated.
    fn set(&mut self, i: usize, x: f64) -> usize {
        self.exprs[i] = Num(x);
        let mut heap = BinaryHeap::new();
        let mut queued = std::collections::HashSet::new();
        heap.push(Reverse((self.rank[i], i)));
        let mut count = 0;
        while let Some(Reverse((_, j))) = heap.pop() {
            let v = eval(&self.exprs[j], &self.vals);
            count += 1;
            if v == self.vals[j] && j != i { continue }      // cutoff: unchanged values do not propagate
            self.vals[j] = v;
            for &r in &self.rdeps[j] { if queued.insert(r) { heap.push(Reverse((self.rank[r], r))) } }
        }
        count
    }
}

fn fanout(n: usize) -> Vec<Expr> {   // one parameter drives everything (the Orbit figure)
    let mut v = vec![Num(0.0)];
    for k in 1..n { v.push(Add(b(Num(271.0)), b(Mul(b(Num(68.0)), b(Sin(b(Add(b(Num(k as f64 * 0.05)), b(Ref(0)))))))))) }
    v
}
fn sparse(n: usize) -> Vec<Expr> {   // many small independent models (a finance panel inside a large world)
    let mut v = vec![];
    for g in 0..n / 5 {
        let o = g * 5;
        v.push(Num(80000.0)); v.push(Num(38000.0)); v.push(Num(2.0));
        v.push(Add(b(Ref(o)), b(Mul(b(Num(-1.0)), b(Add(b(Ref(o + 1)), b(Mul(b(Num(6000.0)), b(Ref(o + 2))))))))));
        v.push(Min(b(Num(270.0)), b(Div(b(Ref(o + 3)), b(Num(200.0))))));
    }
    v
}
fn chain(n: usize) -> Vec<Expr> {    // worst case: every field depends on the previous one
    let mut v = vec![Num(0.0)];
    for k in 1..n { v.push(Add(b(Ref(k - 1)), b(Num(1.0)))) }
    v
}

fn bench(name: &str, n: usize, make: fn(usize) -> Vec<Expr>, target: usize) {
    let t = Instant::now();
    let mut w = World::build(make(n)).unwrap();
    let build = t.elapsed().as_secs_f64() * 1e3;
    let reps = 20;
    let t = Instant::now();
    for r in 0..reps { w.exprs[target] = Num(3.0 + r as f64); w.full(); }
    let full = t.elapsed().as_secs_f64() * 1e3 / reps as f64;
    let t = Instant::now();
    let mut touched = 0;
    for r in 0..reps { touched = w.set(target, 100.0 + r as f64) }
    let inc = t.elapsed().as_secs_f64() * 1e3 / reps as f64;
    // the two strategies must agree
    let snapshot = w.vals.clone(); w.full(); assert!(snapshot == w.vals, "incremental diverged from full");
    println!("{{\"scenario\":\"{name}\",\"fields\":{n},\"index_build_ms\":{build:.3},\"full_ms\":{full:.4},\"incremental_ms\":{inc:.4},\"recomputed\":{touched}}}");
}

fn main() {
    for &n in &[1_000, 10_000, 100_000] {
        bench("fanout", n, fanout, 0);
        bench("sparse", n, sparse, 2);
        bench("chain", n, chain, 0);
    }
    // --- error policy checks ---
    // 1. a cycle is found statically and names its members
    let cyc = World::build(vec![Num(1.0), Add(b(Ref(2)), b(Num(1.0))), Add(b(Ref(1)), b(Num(1.0))), Add(b(Ref(0)), b(Num(1.0)))]);
    assert_eq!(cyc.err(), Some(vec![1, 2]));
    // 2. a runtime fault is a value: it reaches its dependents and nothing else
    let mut w = World::build(vec![Num(4.0), Div(b(Num(100.0)), b(Ref(0))), Add(b(Ref(1)), b(Num(1.0))), Mul(b(Ref(0)), b(Num(2.0)))]).unwrap();
    assert_eq!(w.vals[2], Val::Num(26.0));
    w.set(0, 0.0);
    assert_eq!((w.vals[1], w.vals[2], w.vals[3]), (Val::Err("division by zero"), Val::Err("division by zero"), Val::Num(0.0)));
    w.set(0, 5.0);                                   // and it heals when the input is fixed
    assert_eq!((w.vals[1], w.vals[2]), (Val::Num(20.0), Val::Num(21.0)));
    // 3. lazy `if` makes a guard work
    let mut w = World::build(vec![Num(0.0), If(b(Ref(0)), b(Div(b(Num(100.0)), b(Ref(0)))), b(Num(-1.0)))]).unwrap();
    assert_eq!(w.vals[1], Val::Num(-1.0));
    w.set(0, 4.0);
    assert_eq!(w.vals[1], Val::Num(25.0));
    // 4. cutoff: a clamped result stops propagation
    let mut w = World::build(vec![Num(500.0), Min(b(Num(270.0)), b(Ref(0))), Add(b(Ref(1)), b(Num(1.0))), Add(b(Ref(2)), b(Num(1.0)))]).unwrap();
    assert_eq!(w.set(0, 900.0), 2);                   // input and the clamp only; the two fields behind it are skipped
    // 5. determinism: declaration order does not affect results
    let a = World::build(vec![Num(2.0), Mul(b(Ref(0)), b(Num(3.0))), Add(b(Ref(1)), b(Ref(0)))]).unwrap();
    let c = World::build(vec![Add(b(Ref(1)), b(Ref(2))), Mul(b(Ref(2)), b(Num(3.0))), Num(2.0)]).unwrap();
    assert_eq!((a.vals[2], a.vals[1]), (c.vals[0], c.vals[1]));
    println!("{{\"policy_checks\":\"5 passed: static cycle report, fault as value, healing, lazy if, cutoff, order independence\"}}");
}
