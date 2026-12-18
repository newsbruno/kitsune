//! The code escape hatch: a library function written in WebAssembly text.
//!
//! For work the expression language is poor at (loops, iteration to convergence, numeric
//! kernels). The module is interpreted, never compiled to machine code. It has no imports, so
//! it cannot reach files, the network, the clock or the world; it gets numbers in and returns
//! one number. Work and memory are capped, and running out is a fault value, not a hang.
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder, Val};

pub const MAX_SOURCE: usize = 64 * 1024;
/// Interpreter steps one call may spend.
pub const FUEL: u64 = 20_000_000;
/// Linear memory one call may hold.
pub const MAX_MEMORY: usize = 16 * 1024 * 1024;

thread_local! {
    static CACHE: RefCell<HashMap<u64, Result<(Engine, Module), String>>> = RefCell::new(HashMap::new());
}

fn load(wat: &str) -> Result<(Engine, Module), String> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    wat.hash(&mut h);
    let key = h.finish();
    CACHE.with(|c| {
        c.borrow_mut().entry(key).or_insert_with(|| {
            if wat.len() > MAX_SOURCE {
                return Err(format!("the module is larger than {} KB", MAX_SOURCE / 1024));
            }
            let bytes = wat::parse_str(wat).map_err(|e| format!("not valid WebAssembly text: {}", e.to_string().lines().next().unwrap_or("")))?;
            let mut config = Config::default();
            config.consume_fuel(true);
            let engine = Engine::new(&config);
            let module = Module::new(&engine, &bytes[..]).map_err(|e| format!("the module does not validate: {e}"))?;
            if module.imports().next().is_some() {
                return Err("the module must not import anything; it can only compute".into());
            }
            Ok((engine, module))
        }).clone()
    })
}

fn start(wat: &str) -> Result<(Store<StoreLimits>, wasmi::Func), String> {
    let (engine, module) = load(wat)?;
    let mut store = Store::new(&engine, StoreLimitsBuilder::new().memory_size(MAX_MEMORY).instances(1).memories(1).tables(1).build());
    store.limiter(|limits| limits);
    store.set_fuel(FUEL).map_err(|e| e.to_string())?;
    let instance = Linker::<StoreLimits>::new(&engine).instantiate_and_start(&mut store, &module).map_err(|e| format!("the module could not start: {e}"))?;
    let f = instance.get_func(&store, "f").ok_or("the module must export a function named \"f\"")?;
    Ok((store, f))
}

/// Checks that a module is usable as a function of `arity` numbers.
pub fn check(wat: &str, arity: usize) -> Result<(), String> {
    let (store, f) = start(wat)?;
    let ty = f.ty(&store);
    let f64s = |v: &[wasmi::ValType]| v.iter().all(|t| matches!(t, wasmi::ValType::F64));
    if ty.params().len() != arity || !f64s(ty.params()) || ty.results().len() != 1 || !f64s(ty.results()) {
        return Err(format!("the exported \"f\" must take {arity} f64 parameter{} and return one f64", if arity == 1 { "" } else { "s" }));
    }
    Ok(())
}

pub fn call(wat: &str, args: &[f64]) -> Result<f64, String> {
    let (mut store, f) = start(wat)?;
    let inputs: Vec<Val> = args.iter().map(|x| Val::F64((*x).into())).collect();
    let mut out = [Val::F64(0.0.into())];
    f.call(&mut store, &inputs, &mut out).map_err(|e| {
        let m = e.to_string();
        if m.contains("fuel") { "the function ran out of its work allowance".to_string() } else { format!("the function trapped: {m}") }
    })?;
    match &out[0] {
        Val::F64(v) => Ok(f64::from(*v)),
        _ => Err("the function did not return an f64".into()),
    }
}
