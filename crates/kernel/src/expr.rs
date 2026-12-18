//! Pure prefix expressions. JSON in, compiled tree out, evaluated against field slots.
//!
//!   literal            7, "text", true
//!   reference          ["@", "entity", "field"]
//!   operator           ["+", 1, 2]            see OPS
//!   lazy conditional   ["if", cond, then, else]
//!   lists              ["list", 1, 2], ["range", 0, 90], ["map", list, "t", body], ["filter", list, "t", body],
//!                      ["reduce", list, init, "acc", "t", body], ["find", list, "t", cond] (index or -1); a bound name is read with ["var", "t"]
use crate::value::Value;
use serde_json::Value as J;

pub const MAX_DEPTH: usize = 64;
/// Bytes in one text written into a field.
pub const MAX_TEXT: usize = 4096;
pub const MAX_ARGS: usize = 1024;
/// The longest list, whether stored, computed or made of points.
pub const MAX_LIST: usize = 20_000;
/// Evaluation steps allowed per field before it becomes a fault.
pub const WORK_BUDGET: u32 = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Add, Sub, Mul, Div, Mod, Pow, Min, Max, Sin, Cos, Tan, Atan2, Sqrt, Abs, Floor, Ceil, Round, Pi,
    Eq, Ne, Lt, Le, Gt, Ge, And, Or, Not, Cat, Fmt, List, Range, Len, Get, Sum, Join, Concat, Put, Reverse, Unique, Slice,
    Append, Insert, Remove, Move, Contains, Lower, Upper, Trim, Split, Number, Starts, Today, Days, Date, Tint,
}

/// name, operator, minimum and maximum argument count, one-line meaning (served by `discover`).
pub const OPS: &[(&str, Op, usize, usize, &str)] = &[
    ("+", Op::Add, 1, MAX_ARGS, "sum of numbers"),
    ("-", Op::Sub, 1, MAX_ARGS, "the first number minus the others, or negation with one argument"),
    ("*", Op::Mul, 1, MAX_ARGS, "product of numbers"),
    ("/", Op::Div, 2, 2, "quotient; dividing by zero is a fault value"),
    ("mod", Op::Mod, 2, 2, "remainder, always non-negative for a positive divisor"),
    ("pow", Op::Pow, 2, 2, "power"),
    ("min", Op::Min, 1, MAX_ARGS, "smallest number"),
    ("max", Op::Max, 1, MAX_ARGS, "largest number"),
    ("sin", Op::Sin, 1, 1, "sine, radians"),
    ("cos", Op::Cos, 1, 1, "cosine, radians"),
    ("tan", Op::Tan, 1, 1, "tangent, radians"),
    ("atan2", Op::Atan2, 2, 2, "angle of (y, x)"),
    ("sqrt", Op::Sqrt, 1, 1, "square root"),
    ("abs", Op::Abs, 1, 1, "absolute value"),
    ("floor", Op::Floor, 1, 1, "round down"),
    ("ceil", Op::Ceil, 1, 1, "round up"),
    ("round", Op::Round, 1, 2, "round to nearest, optionally to N decimals"),
    ("pi", Op::Pi, 0, 0, "the constant"),
    ("eq", Op::Eq, 2, 2, "equal"),
    ("ne", Op::Ne, 2, 2, "not equal"),
    ("lt", Op::Lt, 2, 2, "less than"),
    ("le", Op::Le, 2, 2, "less or equal"),
    ("gt", Op::Gt, 2, 2, "greater than"),
    ("ge", Op::Ge, 2, 2, "greater or equal"),
    ("and", Op::And, 1, MAX_ARGS, "all truthy"),
    ("or", Op::Or, 1, MAX_ARGS, "any truthy"),
    ("not", Op::Not, 1, 1, "logical negation"),
    ("cat", Op::Cat, 0, MAX_ARGS, "concatenate as text"),
    ("fmt", Op::Fmt, 1, 2, "number as text with thousands separators and N decimals (default 0)"),
    ("list", Op::List, 0, MAX_ARGS, "a list of the arguments"),
    ("range", Op::Range, 1, 3, "numbers from A up to but excluding B, optional step; one argument counts from 0"),
    ("len", Op::Len, 1, 1, "length of a list or text"),
    ("get", Op::Get, 2, 3, "item of a list at a zero-based index; a third argument is what to give when there is no such item: get(list, find(...), \"\")"),
    ("sum", Op::Sum, 1, 1, "sum of a list of numbers"),
    ("join", Op::Join, 2, 2, "items of a list as text with a separator"),
    ("concat", Op::Concat, 1, MAX_ARGS, "several lists joined end to end into one list"),
    ("put", Op::Put, 3, 3, "a copy of a list with the item at an index replaced: [\"put\", list, index, value]"),
    ("reverse", Op::Reverse, 1, 1, "a list back to front"),
    ("unique", Op::Unique, 1, 1, "a list without its repeats, in the order first seen: the distinct values of a column, to group by"),
    ("slice", Op::Slice, 2, 3, "items of a list (or characters of a text) from a start index up to but excluding an end index; a negative index counts from the end"),
    ("append", Op::Append, 2, 2, "the list with one item added at the end"),
    ("insert", Op::Insert, 3, 3, "the list with an item placed at an index (list, index, item)"),
    ("remove", Op::Remove, 2, 2, "the list without the item at an index; an index outside it leaves the list as it is"),
    ("move", Op::Move, 3, 3, "the list with the item at one index moved to another (list, from, to)"),
    ("contains", Op::Contains, 2, 2, "whether a text contains a piece of text, ignoring case, or a list contains an item"),
    ("lower", Op::Lower, 1, 1, "text in lower case"),
    ("upper", Op::Upper, 1, 1, "text in upper case"),
    ("trim", Op::Trim, 1, 1, "text without spaces at either end"),
    ("split", Op::Split, 2, 2, "text cut into a list of texts at a separator"),
    ("number", Op::Number, 1, 2, "text read as a number, or the second argument (default 0) when it is not one"),
    ("starts", Op::Starts, 2, 2, "whether a text starts with another, ignoring case"),
    ("tint", Op::Tint, 2, 2, "a colour made more see-through: [\"tint\", [\"coral\"], 0.14] is a soft wash of coral for a badge or tile; the number is the share of the colour kept, 0 to 1"),
    ("today", Op::Today, 0, 1, "today's date on the person's clock as text, 2026-12-07; with a number, that many days from today"),
    ("days", Op::Days, 2, 2, "whole days from one YYYY-MM-DD date to another: negative when the second is earlier"),
    ("date", Op::Date, 1, 2, "a YYYY-MM-DD date written for people: \"short\" Dec 18 (the default), \"long\" Dec 18, 2026, \"month\" December 2026, \"weekday\" Friday"),
];

#[derive(Clone, Debug)]
pub enum Expr {
    Lit(Value),
    Slot(usize),
    /// The current item of a repeated group, and its position (see `Compiler::repeat`).
    Item(usize),
    Index(usize),
    Var(usize),
    Call(Op, Vec<Expr>),
    If(Box<[Expr; 3]>),
    Map { filter: bool, list: Box<Expr>, body: Box<Expr> },
    /// Index of the first item for which the body is truthy, or -1.
    Find { list: Box<Expr>, body: Box<Expr> },
    /// The list ordered by a key computed for each item; numbers before text, each ascending.
    Sort { list: Box<Expr>, key: Box<Expr> },
    Reduce { list: Box<Expr>, init: Box<Expr>, body: Box<Expr> },
    /// A library function applied to arguments: arguments are bound, then the body runs.
    Let { args: Vec<Expr>, body: Box<Expr> },
    /// A library function written in WebAssembly text, applied to numbers.
    Native { name: String, wat: std::sync::Arc<str>, args: Vec<Expr> },
    /// Seconds on the viewer's clock. Zero wherever there is no clock.
    Time,
    /// What the person just typed into an entity, as text or as a number when it reads as one.
    Typed,
    /// Pointer position during a drag, in the entity's own coordinates. 0 is x, 1 is y.
    Pointer(usize),
    /// Whether the pointer is over this entity (bit 1), pressing it (bit 2), or it has the keyboard (bit 4), as the
    /// viewer reports it; false everywhere else. The entity is the one whose field is being evaluated.
    Hot(u8, usize),
    /// The window's size in space units, as the viewer reports it: 0 is width, 1 is height. 900 by 540 elsewhere.
    Window(usize),
}

pub struct Compiler<'a> {
    /// Resolves ("entity", "field") to a slot, or explains why it cannot.
    pub resolve: &'a dyn Fn(&str, &str) -> Result<usize, String>,
    pub scope: Vec<String>,
    pub refs: Vec<usize>,
    /// Registered capabilities; entries of type "function" are callable as operators.
    pub library: &'a serde_json::Map<String, J>,
    pub pointer_ok: bool,
    pub typed_ok: bool,
    pub uses_time: bool,
    pub expanding: Vec<String>,
    /// The entity whose field is being compiled, for hover, pressed and focus. usize::MAX where there is none.
    pub entity: usize,
    pub uses_pointer: bool,
    pub uses_window: bool,
    /// The repeated groups this expression is inside, outermost first: name, and the number `Expr::Item` gets.
    pub repeat: &'a [(String, usize)],
    /// The ones whose item it reads.
    pub items: Vec<usize>,
}

impl<'a> Compiler<'a> {
    pub fn new(resolve: &'a dyn Fn(&str, &str) -> Result<usize, String>, library: &'a serde_json::Map<String, J>) -> Compiler<'a> {
        Compiler { resolve, scope: vec![], refs: vec![], library, pointer_ok: false, typed_ok: false, uses_time: false, expanding: vec![], entity: usize::MAX, uses_pointer: false, uses_window: false, repeat: &[], items: vec![] }
    }
}

fn name(j: &J) -> Result<&str, String> {
    match j.as_str() {
        Some(s) if crate::is_ident(s) => Ok(s),
        _ => Err("expected a name such as \"t\"".into()),
    }
}

/// The value of a field that holds plain data (a number, a text, a truth value, or a list of them), or None
/// when it is an expression or breaks a limit, which compiling it then says.
pub fn literal(j: &J, depth: usize) -> Option<Value> {
    fn read(j: &J, depth: usize, left: &mut u32) -> Option<Value> {
        *left = left.checked_sub(1)?;
        if depth > MAX_DEPTH {
            return None;
        }
        match j {
            J::Number(n) => n.as_f64().filter(|x| x.is_finite()).map(Value::Num),
            J::String(s) => (s.len() <= MAX_TEXT).then(|| Value::str(s.as_str())),
            J::Bool(b) => Some(Value::Bool(*b)),
            J::Array(a) if a.len() <= MAX_LIST + 1 && a.first().and_then(J::as_str) == Some("list") => {
                let mut out = Vec::with_capacity(a.len() - 1);
                for x in &a[1..] {
                    out.push(read(x, depth + 1, left)?);
                }
                Some(Value::list(out))
            }
            _ => None,
        }
    }
    read(j, depth, &mut WORK_BUDGET.clone())
}

impl Compiler<'_> {
    pub fn compile(&mut self, j: &J, depth: usize) -> Result<Expr, String> {
        if depth > MAX_DEPTH {
            return Err(format!("expression nested deeper than {MAX_DEPTH}"));
        }
        let items = match j {
            J::Number(n) => {
                return match n.as_f64() {
                    Some(x) if x.is_finite() => Ok(Expr::Lit(Value::Num(x))),
                    _ => Err("number is not finite".into()),
                };
            }
            J::String(s) if s.len() <= MAX_TEXT => return Ok(Expr::Lit(Value::str(s.as_str()))),
            J::String(_) => return Err("text literal longer than 4096 bytes".into()),
            J::Bool(b) => return Ok(Expr::Lit(Value::Bool(*b))),
            J::Null => return Err("null is not a value; omit the field instead".into()),
            J::Object(_) => return Err("an object is not an expression; use [\"operator\", arguments...]".into()),
            J::Array(a) => a,
        };
        let Some(op) = items.first().and_then(J::as_str) else {
            return Err("an expression is [\"operator\", arguments...]; for a literal list use [\"list\", ...]".into());
        };
        let args = &items[1..];
        if matches!(op, "item" | "index") && !self.repeat.is_empty() && self.expanding.is_empty() {
            let group = match args {
                [] => self.repeat.last(),
                [J::String(n)] => self.repeat.iter().rfind(|g| g.0 == *n),
                _ => None,
            };
            let Some(&(_, g)) = group else { return Err(format!("{op} names no repeated group around this")) };
            if op == "index" {
                return Ok(Expr::Index(g));
            }
            self.items.push(g);
            return Ok(Expr::Item(g));
        }
        // the sum of something computed from each item, written like map and filter: the sum of that map
        if op == "sum" && args.len() == 3 && args[1].is_string() {
            return self.compile(&serde_json::json!(["sum", ["map", args[0], args[1], args[2]]]), depth);
        }
        // a list of plain values (stored records, usually) is data, not a program: it is taken as it stands, and
        // may be as long as any other list
        if op == "list" {
            if let Some(v) = literal(j, depth) {
                return Ok(Expr::Lit(v));
            }
            if args.len() > MAX_LIST {
                return Err(format!("a list longer than {MAX_LIST}"));
            }
        } else if args.len() > MAX_ARGS {
            return Err(format!("more than {MAX_ARGS} arguments"));
        }
        let sub = |c: &mut Self, j: &J| c.compile(j, depth + 1);
        match op {
            "@" => {
                if args.len() != 2 {
                    return Err("a reference is [\"@\", \"entity\", \"field\"]".into());
                }
                let slot = (self.resolve)(name(&args[0])?, name(&args[1])?)?;
                self.refs.push(slot);
                Ok(Expr::Slot(slot))
            }
            "var" => {
                let n = args.first().map(name).transpose()?.ok_or("var needs a name")?;
                match self.scope.iter().rposition(|s| s == n) {
                    Some(i) => Ok(Expr::Var(i)),
                    None => Err(format!("unknown variable \"{n}\"; it must be bound by map, filter or reduce")),
                }
            }
            "if" => {
                if args.len() != 3 {
                    return Err("if needs a condition, a then value and an else value".into());
                }
                Ok(Expr::If(Box::new([sub(self, &args[0])?, sub(self, &args[1])?, sub(self, &args[2])?])))
            }
            "map" | "filter" => {
                if args.len() != 3 {
                    return Err(format!("{op} is [\"{op}\", list, \"name\", body]"));
                }
                let list = sub(self, &args[0])?;
                self.scope.push(name(&args[1])?.to_string());
                let body = sub(self, &args[2]);
                self.scope.pop();
                Ok(Expr::Map { filter: op == "filter", list: Box::new(list), body: Box::new(body?) })
            }
            "find" => {
                if args.len() != 3 {
                    return Err("find is [\"find\", list, \"name\", condition]: the index of the first item that meets it, or -1".into());
                }
                let list = sub(self, &args[0])?;
                self.scope.push(name(&args[1])?.to_string());
                let body = sub(self, &args[2]);
                self.scope.pop();
                Ok(Expr::Find { list: Box::new(list), body: Box::new(body?) })
            }
            "sort" => {
                if args.len() != 3 {
                    return Err("sort is [\"sort\", list, \"name\", key], ascending; wrap it in reverse for descending".into());
                }
                let list = sub(self, &args[0])?;
                self.scope.push(name(&args[1])?.to_string());
                let key = sub(self, &args[2]);
                self.scope.pop();
                Ok(Expr::Sort { list: Box::new(list), key: Box::new(key?) })
            }
            "reduce" => {
                if args.len() != 5 {
                    return Err("reduce is [\"reduce\", list, initial, \"acc\", \"name\", body]".into());
                }
                let (list, init) = (sub(self, &args[0])?, sub(self, &args[1])?);
                self.scope.push(name(&args[2])?.to_string());
                self.scope.push(name(&args[3])?.to_string());
                let body = sub(self, &args[4]);
                self.scope.pop();
                self.scope.pop();
                Ok(Expr::Reduce { list: Box::new(list), init: Box::new(init), body: Box::new(body?) })
            }
            "time" if args.is_empty() => {
                self.uses_time = true;
                Ok(Expr::Time)
            }
            "hover" | "pressed" | "focus" if args.is_empty() => {
                self.uses_pointer = true;
                Ok(Expr::Hot(match op { "hover" => 1, "pressed" => 2, _ => 4 }, self.entity))
            }
            "window" => match (args.first().and_then(J::as_str), args.len()) {
                (Some("w"), 1) => { self.uses_window = true; Ok(Expr::Window(0)) }
                (Some("h"), 1) => { self.uses_window = true; Ok(Expr::Window(1)) }
                _ => Err("window is [\"window\", \"w\"] or [\"window\", \"h\"]: the size of the window the space is shown in".into()),
            },
            "typed" if args.is_empty() => {
                if self.typed_ok {
                    Ok(Expr::Typed)
                } else {
                    Err("[\"typed\"] (what the person typed) is only available inside an edit behaviour".into())
                }
            }
            "dt" if args.is_empty() => {
                if self.pointer_ok {
                    Ok(Expr::Pointer(0))
                } else {
                    Err("[\"dt\"] (seconds since the last step) is only available inside a tick behaviour".into())
                }
            }
            "pointer" => match (self.pointer_ok, args.first().and_then(J::as_str), args.len()) {
                (true, Some("x"), 1) => Ok(Expr::Pointer(0)),
                (true, Some("y"), 1) => Ok(Expr::Pointer(1)),
                (false, _, _) => Err("[\"pointer\", \"x\"] is only available inside a drag action".into()),
                _ => Err("pointer takes \"x\" or \"y\"".into()),
            },
            _ => {
                // a space may override a theme colour with a state named theme.<name>
                if args.is_empty() && self.library.get(op).is_some_and(|f| f["type"] == "function") {
                    if let Ok(slot) = (self.resolve)(&format!("theme.{op}"), "value") {
                        self.refs.push(slot);
                        return Ok(Expr::Slot(slot));
                    }
                }
                let Some(&(_, code, lo, hi, _)) = OPS.iter().find(|o| o.0 == op) else {
                    let Some(f) = self.library.get(op).filter(|f| f["type"] == "function") else {
                        // plain values whose first is no operator's name can only be meant as a list of
                        // them. A first value that could be a misspelt operator is still refused, with the way
                        // to write a list
                        let plain = items.iter().all(|i| i.is_string() || i.is_number() || i.is_boolean());
                        let could_be_op = !op.is_empty() && op.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.');
                        if plain && !could_be_op {
                            return Ok(Expr::Call(Op::List, items.iter().map(|i| sub(self, i)).collect::<Result<_, _>>()?));
                        }
                        return Err(format!("unknown operator \"{op}\"{}", if plain { "; a list of values is written [\"list\", ...]" } else { "" }));
                    };
                    let params: Vec<&str> = f["params"].as_array().map(|p| p.iter().filter_map(J::as_str).collect()).unwrap_or_default();
                    if params.len() != args.len() {
                        return Err(format!("\"{op}\" takes {} arguments ({}), got {}", params.len(), params.join(", "), args.len()));
                    }
                    if self.expanding.iter().any(|n| n == op) || self.expanding.len() > 16 {
                        return Err(format!("\"{op}\" calls itself; functions cannot be recursive"));
                    }
                    let args: Vec<Expr> = args.iter().map(|a| sub(self, a)).collect::<Result<_, _>>()?;
                    if let Some(wat) = f["wat"].as_str() {
                        return Ok(Expr::Native { name: op.to_string(), wat: wat.into(), args });
                    }
                    self.expanding.push(op.to_string());
                    self.scope.extend(params.iter().map(|p| p.to_string()));
                    let body = self.compile(&f["body"], depth + 1);
                    self.scope.truncate(self.scope.len() - params.len());
                    self.expanding.pop();
                    return Ok(Expr::Let { args, body: Box::new(body.map_err(|m| format!("in function \"{op}\": {m}"))?) });
                };
                if args.len() < lo || args.len() > hi {
                    return Err(format!("\"{op}\" takes {lo}{} arguments, got {}", if hi == lo { String::new() } else if hi == MAX_ARGS { " or more".into() } else { format!(" to {hi}") }, args.len()));
                }
                Ok(Expr::Call(code, args.iter().map(|a| sub(self, a)).collect::<Result<_, _>>()?))
            }
        }
    }
}

/// Where an expression's references are read from.
pub enum Slots<'a> {
    Flat(&'a [Value]),
    Here(crate::live::Here<'a>),
}

pub struct Eval<'a> {
    pub slots: Slots<'a>,
    pub env: Vec<Value>,
    pub work: u32,
    pub time: f64,
    pub pointer: [f64; 2],
    pub typed: Option<Value>,
    /// Per entity: 1 hovered, 2 pressed, 4 focused (see Expr::Hot).
    pub hot: &'a [u8],
    pub window: [f64; 2],
}

fn group_thousands(x: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, x.abs());
    let (int, frac) = s.split_once('.').map_or((s.as_str(), ""), |(a, b)| (a, b));
    let mut out = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    let sign = if x < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') { "-" } else { "" };
    if frac.is_empty() { format!("{sign}{out}") } else { format!("{sign}{out}.{frac}") }
}

impl Eval<'_> {
    pub fn new(slots: &[Value]) -> Eval<'_> {
        Eval::over(Slots::Flat(slots))
    }
    pub fn over(slots: Slots<'_>) -> Eval<'_> {
        Eval { slots, env: Vec::new(), work: 0, time: 0.0, pointer: [0.0; 2], typed: None, hot: &[], window: [900.0, 540.0] }
    }
    pub fn eval(&mut self, e: &Expr) -> Value {
        self.work += 1;
        if self.work > WORK_BUDGET {
            return Value::fault("expression does too much work");
        }
        match e {
            Expr::Lit(v) => v.clone(),
            Expr::Slot(i) => match &self.slots {
                Slots::Flat(s) => s[*i].clone(),
                Slots::Here(h) => h.slot(*i),
            },
            Expr::Item(g) => match &self.slots {
                Slots::Here(h) => {
                    // written out, this is ["get", list, index]: the same work
                    self.work += 2;
                    h.item(*g)
                }
                Slots::Flat(_) => Value::fault("no item here"),
            },
            Expr::Index(g) => match &self.slots {
                Slots::Here(h) => Value::Num(h.index(*g) as f64),
                Slots::Flat(_) => Value::fault("no index here"),
            },
            Expr::Var(i) => self.env.get(*i).cloned().unwrap_or_else(|| Value::fault("unbound variable")),
            Expr::Time => Value::Num(self.time),
            Expr::Typed => self.typed.clone().unwrap_or_else(|| Value::str("")),
            Expr::Native { name, wat, args } => {
                let mut nums = Vec::with_capacity(args.len());
                for a in args {
                    match self.eval(a) {
                        Value::Num(x) => nums.push(x),
                        f @ Value::Fault(_) => return f,
                        other => return Value::fault(format!("\"{name}\" needs numbers, got {}", kind(&other))),
                    }
                }
                self.work += 1000;
                match crate::native::call(wat, &nums) {
                    Ok(x) if x.is_finite() => Value::Num(x),
                    Ok(_) => Value::fault(format!("\"{name}\" result is not a finite number")),
                    Err(m) => Value::fault(format!("\"{name}\": {m}")),
                }
            }
            Expr::Pointer(i) => Value::Num(self.pointer[*i]),
            Expr::Hot(bit, e) => Value::Bool(self.hot.get(*e).is_some_and(|h| h & bit != 0)),
            Expr::Window(i) => Value::Num(self.window[*i]),
            Expr::Let { args, body } => {
                let mut bound = Vec::with_capacity(args.len());
                for a in args {
                    match self.eval(a) {
                        f @ Value::Fault(_) => return f,
                        v => bound.push(v),
                    }
                }
                let n = bound.len();
                self.env.extend(bound);
                let v = self.eval(body);
                self.env.truncate(self.env.len() - n);
                v
            }
            Expr::If(p) => match self.eval(&p[0]) {
                f @ Value::Fault(_) => f,
                c => if c.truthy() { self.eval(&p[1]) } else { self.eval(&p[2]) },
            },
            Expr::Map { filter, list, body } => {
                let items = match self.eval(list) {
                    Value::List(l) => l,
                    f @ Value::Fault(_) => return f,
                    _ => return Value::fault("map and filter need a list"),
                };
                let mut out = Vec::with_capacity(items.len());
                for item in items.iter().cloned() {
                    self.env.push(item);
                    let v = self.eval(body);
                    let item = self.env.pop().unwrap();
                    if v.is_fault() {
                        return v;
                    }
                    if !*filter {
                        out.push(v)
                    } else if v.truthy() {
                        out.push(item)
                    }
                }
                Value::list(out)
            }
            Expr::Find { list, body } => {
                let items = match self.eval(list) {
                    Value::List(l) => l,
                    f @ Value::Fault(_) => return f,
                    _ => return Value::fault("find needs a list"),
                };
                for (i, item) in items.iter().cloned().enumerate() {
                    self.env.push(item);
                    let v = self.eval(body);
                    self.env.pop();
                    if v.is_fault() {
                        return v;
                    }
                    if v.truthy() {
                        return Value::Num(i as f64);
                    }
                }
                Value::Num(-1.0)
            }
            Expr::Sort { list, key } => {
                let items = match self.eval(list) {
                    Value::List(l) => l,
                    f @ Value::Fault(_) => return f,
                    _ => return Value::fault("sort needs a list"),
                };
                let mut keyed = Vec::with_capacity(items.len());
                for item in items.iter().cloned() {
                    self.env.push(item);
                    let k = self.eval(key);
                    let item = self.env.pop().unwrap();
                    if k.is_fault() {
                        return k;
                    }
                    keyed.push((k, item));
                }
                keyed.sort_by(|a, b| match (&a.0, &b.0) {
                    (Value::Num(x), Value::Num(y)) => x.total_cmp(y),
                    (Value::Num(_), _) => std::cmp::Ordering::Less,
                    (_, Value::Num(_)) => std::cmp::Ordering::Greater,
                    (x, y) => x.text().to_lowercase().cmp(&y.text().to_lowercase()),
                });
                Value::list(keyed.into_iter().map(|k| k.1).collect())
            }
            Expr::Reduce { list, init, body } => {
                let items = match self.eval(list) {
                    Value::List(l) => l,
                    f @ Value::Fault(_) => return f,
                    _ => return Value::fault("reduce needs a list"),
                };
                let mut acc = self.eval(init);
                for item in items.iter().cloned() {
                    if acc.is_fault() {
                        return acc;
                    }
                    self.env.push(acc);
                    self.env.push(item);
                    acc = self.eval(body);
                    self.env.pop();
                    self.env.pop();
                }
                acc
            }
            Expr::Call(op, args) => {
                // short-circuit forms first
                if matches!(op, Op::And | Op::Or) {
                    let want = *op == Op::Or;
                    for a in args {
                        match self.eval(a) {
                            f @ Value::Fault(_) => return f,
                            v if v.truthy() == want => return Value::Bool(want),
                            _ => {}
                        }
                    }
                    return Value::Bool(!want);
                }
                let mut v = Vec::with_capacity(args.len());
                for a in args {
                    match self.eval(a) {
                        f @ Value::Fault(_) => return f,
                        x => v.push(x),
                    }
                }
                self.call(*op, v)
            }
        }
    }

    fn call(&mut self, op: Op, v: Vec<Value>) -> Value {
        let label = || OPS.iter().find(|o| o.1 == op).map_or("?", |o| o.0);
        let nums = || -> Result<Vec<f64>, Value> {
            v.iter().map(|x| x.num().ok_or_else(|| Value::fault(format!("\"{}\" needs numbers, got {}", label(), kind(x))))).collect()
        };
        let finite = |x: f64| if x.is_finite() { Value::Num(x) } else { Value::fault(format!("\"{}\" result is not a finite number", label())) };
        macro_rules! n {
            () => {
                match nums() {
                    Ok(n) => n,
                    Err(f) => return f,
                }
            };
        }
        match op {
            Op::Add => finite(n!().iter().sum()),
            Op::Mul => finite(n!().iter().product()),
            Op::Sub => { let n = n!(); finite(if n.len() == 1 { -n[0] } else { n[0] - n[1..].iter().sum::<f64>() }) }
            Op::Div => { let n = n!(); if n[1] == 0.0 { Value::fault("division by zero") } else { finite(n[0] / n[1]) } }
            Op::Mod => { let n = n!(); if n[1] == 0.0 { Value::fault("modulo by zero") } else { finite(n[0].rem_euclid(n[1])) } }
            Op::Pow => { let n = n!(); finite(n[0].powf(n[1])) }
            Op::Min => finite(n!().into_iter().fold(f64::INFINITY, f64::min)),
            Op::Max => finite(n!().into_iter().fold(f64::NEG_INFINITY, f64::max)),
            Op::Sin => finite(n!()[0].sin()),
            Op::Cos => finite(n!()[0].cos()),
            Op::Tan => finite(n!()[0].tan()),
            Op::Atan2 => { let n = n!(); finite(n[0].atan2(n[1])) }
            Op::Sqrt => { let n = n!(); if n[0] < 0.0 { Value::fault("square root of a negative number") } else { finite(n[0].sqrt()) } }
            Op::Abs => finite(n!()[0].abs()),
            Op::Floor => finite(n!()[0].floor()),
            Op::Ceil => finite(n!()[0].ceil()),
            Op::Round => { let n = n!(); let k = 10f64.powi(n.get(1).copied().unwrap_or(0.0).clamp(0.0, 12.0) as i32); finite((n[0] * k).round() / k) }
            Op::Pi => Value::Num(std::f64::consts::PI),
            Op::Eq => Value::Bool(v[0] == v[1]),
            Op::Ne => Value::Bool(v[0] != v[1]),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                // two texts compare in order, so dates written as YYYY-MM-DD compare as dates
                if let (Value::Str(a), Value::Str(b)) = (&v[0], &v[1]) {
                    return Value::Bool(match op { Op::Lt => a < b, Op::Le => a <= b, Op::Gt => a > b, _ => a >= b });
                }
                let n = n!();
                Value::Bool(match op { Op::Lt => n[0] < n[1], Op::Le => n[0] <= n[1], Op::Gt => n[0] > n[1], _ => n[0] >= n[1] })
            }
            Op::Not => Value::Bool(!v[0].truthy()),
            Op::And | Op::Or => unreachable!(),
            Op::Cat => Value::str(v.iter().map(Value::text).collect::<String>()),
            Op::Fmt => { let n = n!(); Value::str(group_thousands(n[0], n.get(1).copied().unwrap_or(0.0).clamp(0.0, 12.0) as usize)) }
            Op::List => Value::list(v),
            Op::Range => {
                let n = n!();
                let (a, b, step) = match n.len() { 1 => (0.0, n[0], 1.0), 2 => (n[0], n[1], 1.0), _ => (n[0], n[1], n[2]) };
                if step == 0.0 {
                    return Value::fault("range step is zero");
                }
                let count = ((b - a) / step).ceil().max(0.0);
                if count > MAX_LIST as f64 {
                    return Value::fault(format!("range longer than {MAX_LIST}"));
                }
                self.work += count as u32;
                Value::list((0..count as usize).map(|i| Value::Num(a + step * i as f64)).collect())
            }
            Op::Len => match &v[0] {
                Value::List(l) => Value::Num(l.len() as f64),
                Value::Str(s) => Value::Num(s.chars().count() as f64),
                x => Value::fault(format!("\"len\" needs a list or text, got {}", kind(x))),
            },
            Op::Get => match (&v[0], v[1].num()) {
                (Value::List(l), Some(i)) if i >= 0.0 && (i as usize) < l.len() && i.fract() == 0.0 => l[i as usize].clone(),
                // a record that may not be there: what to give instead
                // only a place that may be empty: a field that does not exist is a mistake, and stays one
                (Value::List(_), Some(_)) if v.len() == 3 => v[2].clone(),
                (Value::List(_), None) if matches!(v[1], Value::Str(_)) => Value::fault(format!("\"get\" needs a whole-number index: {} is not a field of a state that has a shape (name it \"state.field\" after the state whose shape lists the field, or count from 0)", v[1].to_json())),
                (Value::List(l), Some(i)) => Value::fault(format!("index {i} is outside a list of {}", l.len())),
                _ => Value::fault("\"get\" needs a list and a whole-number index"),
            },
            Op::Sum => match &v[0] {
                Value::List(l) => match l.iter().map(Value::num).sum::<Option<f64>>() {
                    Some(s) => finite(s),
                    None => Value::fault("\"sum\" needs a list of numbers"),
                },
                x => Value::fault(format!("\"sum\" needs a list, got {}", kind(x))),
            },
            Op::Concat => {
                let mut out = vec![];
                for part in v {
                    match part {
                        Value::List(l) => out.extend(l.iter().cloned()),
                        x => return Value::fault(format!("\"concat\" needs lists, got {}", kind(&x))),
                    }
                    if out.len() > MAX_LIST {
                        return Value::fault(format!("list longer than {MAX_LIST}"));
                    }
                }
                self.work += out.len() as u32;
                Value::list(out)
            }
            Op::Put => match (&v[0], v[1].num()) {
                (Value::List(l), Some(i)) if i >= 0.0 && i.fract() == 0.0 && (i as usize) < l.len() => {
                    let mut out = l.to_vec();
                    out[i as usize] = v[2].clone();
                    Value::list(out)
                }
                (Value::List(l), Some(i)) => Value::fault(format!("index {i} is outside a list of {}", l.len())),
                _ => Value::fault("\"put\" needs a list, a whole-number index and a value"),
            },
            Op::Reverse => match &v[0] {
                Value::List(l) => Value::list(l.iter().rev().cloned().collect()),
                x => Value::fault(format!("\"reverse\" needs a list, got {}", kind(x))),
            },
            Op::Unique => match &v[0] {
                Value::List(l) => {
                    let mut seen: Vec<Value> = vec![];
                    for x in l.iter() {
                        if !seen.contains(x) {
                            seen.push(x.clone());
                        }
                    }
                    Value::list(seen)
                }
                x => Value::fault(format!("\"unique\" needs a list, got {}", kind(x))),
            },
            // a negative bound counts from the end: ["slice", steps, -3] is the last three
            Op::Slice => {
                let span = |n: usize, a: f64, end: Option<f64>| {
                    let at = |x: f64| if x < 0.0 { (n as f64 + x).max(0.0) as usize } else { (x as usize).min(n) };
                    let a = at(a);
                    (a, end.map_or(n, at).max(a))
                };
                match (&v[0], v[1].num(), v.get(2).map(|e| e.num())) {
                    (Value::List(l), Some(a), end) if end != Some(None) => {
                        let (a, b) = span(l.len(), a, end.flatten());
                        Value::list(l[a..b].to_vec())
                    }
                    (Value::Str(t), Some(a), end) if end != Some(None) => {
                        let chars: Vec<char> = t.chars().collect();
                        let (a, b) = span(chars.len(), a, end.flatten());
                        Value::str(chars[a..b].iter().collect::<String>())
                    }
                    _ => Value::fault("\"slice\" needs a list or text and whole-number bounds"),
                }
            }
            Op::Append => match &v[0] {
                Value::List(l) => { let mut out = l.to_vec(); out.push(v[1].clone()); Value::list(out) }
                x => Value::fault(format!("\"append\" needs a list, got {}", kind(x))),
            },
            Op::Insert => match (&v[0], v[1].num()) {
                (Value::List(l), Some(i)) => { let mut out = l.to_vec(); out.insert((i.max(0.0) as usize).min(l.len()), v[2].clone()); Value::list(out) }
                _ => Value::fault("\"insert\" needs a list, an index and an item"),
            },
            Op::Remove => match (&v[0], v[1].num()) {
                (Value::List(l), Some(i)) => { let mut out = l.to_vec(); if i >= 0.0 && (i as usize) < l.len() { out.remove(i as usize); } Value::list(out) }
                _ => Value::fault("\"remove\" needs a list and an index"),
            },
            Op::Move => match (&v[0], v[1].num(), v[2].num()) {
                (Value::List(l), Some(a), Some(b)) if a >= 0.0 && (a as usize) < l.len() => {
                    let mut out = l.to_vec();
                    let item = out.remove(a as usize);
                    out.insert((b.max(0.0) as usize).min(out.len()), item);
                    Value::list(out)
                }
                (Value::List(_), ..) => v[0].clone(),
                _ => Value::fault("\"move\" needs a list and two indexes"),
            },
            Op::Contains => match &v[0] {
                Value::List(l) => Value::Bool(l.contains(&v[1])),
                x => Value::Bool(x.text().to_lowercase().contains(&v[1].text().to_lowercase())),
            },
            Op::Starts => Value::Bool(v[0].text().to_lowercase().starts_with(&v[1].text().to_lowercase())),
            Op::Tint => {
                let (c, share) = (v[0].text(), v[1].num().unwrap_or(1.0).clamp(0.0, 1.0));
                let hex = |i: usize| c.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
                match (c.len(), c.starts_with('#'), hex(1), hex(3), hex(5)) {
                    (7 | 9, true, Some(_), Some(_), Some(_)) => {
                        let alpha = if c.len() == 9 { hex(7).unwrap_or(255) } else { 255 };
                        Value::str(format!("{}{:02x}", &c[..7], (f64::from(alpha) * share).round() as u8))
                    }
                    _ => Value::fault("tint needs a colour such as [\"coral\"] or \"#81e5c3\""),
                }
            }
            Op::Today => match v.first().map(|x| x.num()) {
                Some(None) => Value::fault("today takes a number of days"),
                n => Value::str(crate::date::iso(crate::date::today() + n.flatten().unwrap_or(0.0).round().clamp(-400000.0, 400000.0) as i64)),
            },
            Op::Days => match (crate::date::parse(&v[0].text()), crate::date::parse(&v[1].text())) {
                (Some(a), Some(b)) => Value::Num((b - a) as f64),
                _ => Value::fault("days needs two dates written as YYYY-MM-DD"),
            },
            Op::Date => match crate::date::parse(&v[0].text()) {
                // text that is not a date is shown as it is, so a half-typed date does not break the page
                None => Value::str(v[0].text()),
                Some(d) => crate::date::written(d, &v.get(1).map(|s| s.text()).unwrap_or_default()).map_or_else(|| Value::fault("date styles are short, long, month and weekday"), Value::str),
            },
            Op::Lower => Value::str(v[0].text().to_lowercase()),
            Op::Upper => Value::str(v[0].text().to_uppercase()),
            Op::Trim => Value::str(v[0].text().trim().to_string()),
            Op::Split => {
                let (t, sep) = (v[0].text(), v[1].text());
                if sep.is_empty() { Value::list(t.chars().map(|c| Value::str(c.to_string())).collect()) } else { Value::list(t.split(sep.as_str()).map(|x| Value::str(x.to_string())).collect()) }
            }
            Op::Number => match &v[0] {
                Value::Num(x) => Value::Num(*x),
                x => x.text().trim().replace(',', "").trim_start_matches('$').parse::<f64>().ok().filter(|n| n.is_finite()).map(Value::Num).unwrap_or_else(|| v.get(1).cloned().unwrap_or(Value::Num(0.0))),
            },
            Op::Join => match &v[0] {
                Value::List(l) => Value::str(l.iter().map(Value::text).collect::<Vec<_>>().join(&v[1].text())),
                x => Value::fault(format!("\"join\" needs a list, got {}", kind(x))),
            },
        }
    }
}

pub fn kind(v: &Value) -> &'static str {
    match v {
        Value::Num(_) => "a number",
        Value::Str(_) => "text",
        Value::Bool(_) => "a boolean",
        Value::List(_) => "a list",
        Value::Fault(_) => "a fault",
    }
}
