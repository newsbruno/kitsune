//! The engine's own cost for the nine table actions of js-framework-benchmark, without a window: saving the
//! press, reading the world back, working the space out for the screen and making its drawing commands.
//!
//!     cargo run --release -p medium-store --example table [WORLD.db]
//!
//! With a world file, works on a copy of it, so the rest of a real world is there too.
use medium_kernel::{Ambient, project_in};
use medium_render::{Fonts, commands_for, lighten};
use medium_store::{HUMAN, Store};
use serde_json::{Value as J, json};
use std::time::Instant;

struct Bench {
    store: Store,
    fonts: Fonts,
    amb: Ambient,
}

impl Bench {
    fn press(&mut self, id: &str) -> Result<[f64; 4], String> {
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let rev = self.store.head().unwrap();
        self.store.commit(&json!({"base": rev, "author": HUMAN, "ops": [{"op": "activate", "space": "bench", "id": id}]})).map_err(|e| e.message)?;
        let save = ms(t);
        let t = Instant::now();
        let (_, mut world) = self.store.read_live().unwrap();
        lighten(&mut world);
        let read = ms(t);
        let t = Instant::now();
        let p = project_in(world.space("bench").unwrap(), &world.library, 0.0, &self.fonts, &self.amb).map_err(|e| e.message)?;
        let work = ms(t);
        let t = Instant::now();
        let cmds = commands_for(&world, "bench", &p, 0.0, &self.fonts, 2, 1.0);
        std::hint::black_box(&cmds);
        Ok([save, read, work, ms(t)])
    }
}

fn main() {
    let dir = std::env::temp_dir().join(format!("medium-table-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("world.db");
    if let Some(from) = std::env::args().nth(1) {
        std::fs::copy(from, &file).unwrap();
    }
    let mut store = Store::open(&file, Some(include_str!("../../../worlds/initial.json"))).unwrap();
    let mut make: J = serde_json::from_str(include_str!("../../../evals/table/space.json")).unwrap();
    make["base"] = json!(store.head().unwrap());
    store.commit(&make).unwrap();
    let mut b = Bench { store, fonts: Fonts::system(), amb: Ambient { window: [1256.0, 600.0], ..Ambient::default() } };
    // (action, what puts the table in the state it needs before each press, the press)
    let all: &[(&str, &[&str], &str)] = &[
        ("create 1,000", &["clear"], "run"),
        ("replace 1,000", &["run"], "run"),
        ("update 10th", &["run"], "update"),
        ("select", &["run", "lab.4"], "lab.1"),
        ("swap", &["run"], "swaprows"),
        ("remove", &["run"], "del.3"),
        ("create 10,000", &["clear"], "runlots"),
        ("append 1,000", &["run"], "add"),
        ("clear", &["run"], "clear"),
    ];
    // one action over and over, for a profiler: MEDIUM_TABLE_ONLY="select" MEDIUM_TABLE_RUNS=2000
    let only = std::env::var("MEDIUM_TABLE_ONLY").ok();
    let times = std::env::var("MEDIUM_TABLE_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(9);
    println!("{:14} {:>8} {:>8} {:>8} {:>8} {:>8}", "ms, median", "total", "save", "read", "work out", "commands");
    for (name, before, press) in all.iter().filter(|a| only.as_deref().is_none_or(|o| a.0.starts_with(o))) {
        let mut runs: Vec<[f64; 4]> = vec![];
        let mut refused = None;
        for n in 0..times {
            // the table itself is made once when only the selection moves
            for p in before.iter().skip(usize::from(n > 0 && *name == "select")) {
                b.press(p).unwrap();
            }
            match b.press(press) {
                Ok(r) => runs.push(r),
                Err(e) => { refused = Some(e); break; }
            }
        }
        if let Some(e) = refused {
            println!("{name:14} refused: {e}");
            continue;
        }
        let mid = |f: &dyn Fn(&[f64; 4]) -> f64| { let mut v: Vec<f64> = runs.iter().map(f).collect(); v.sort_by(f64::total_cmp); v[v.len() / 2] };
        println!("{name:14} {:8.2} {:8.2} {:8.2} {:8.2} {:8.2}", mid(&|r| r.iter().sum()), mid(&|r| r[0]), mid(&|r| r[1]), mid(&|r| r[2]), mid(&|r| r[3]));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
