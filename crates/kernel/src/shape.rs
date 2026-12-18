//! Contracts. A state may declare the shape its value must have; the engine checks it on every
//! change, with a plain yes or no. This is what lets two agents build halves of one system: the
//! half that provides data and the half that uses it agree on a shape, and neither can break it.
//!
//!   "number" | "text" | "bool" | "any"
//!   ["list", S]                      a list whose every item fits S
//!   ["row", ["name", S], ...]        a fixed-length list; each position has a name and a shape
//!   ["one", "a", "b", ...]           one of these texts
use crate::Value;
use serde_json::Value as J;

/// Checks that a shape is well formed. The error says what is wrong with it.
pub fn check(s: &J) -> Result<(), String> {
    match s {
        J::String(t) if ["number", "text", "bool", "any"].contains(&t.as_str()) => Ok(()),
        J::Array(a) => match a.first().and_then(J::as_str) {
            Some("list") if a.len() == 2 => check(&a[1]),
            Some("row") if a.len() >= 2 && a.len() <= 33 => a[1..].iter().try_for_each(|f| match f.as_array().map(Vec::as_slice) {
                Some([J::String(n), s]) if crate::is_ident(n) => check(s),
                _ => Err("each position of a row is [\"name\", shape]".into()),
            }),
            Some("one") if a.len() >= 2 && a[1..].iter().all(J::is_string) => Ok(()),
            _ => Err("a shape is \"number\", \"text\", \"bool\", \"any\", [\"list\", shape], [\"row\", [\"name\", shape], ...] or [\"one\", \"a\", \"b\", ...]".into()),
        },
        _ => Err("a shape is \"number\", \"text\", \"bool\", \"any\", [\"list\", shape], [\"row\", ...] or [\"one\", ...]".into()),
    }
}

fn describe(v: &Value) -> String {
    match v {
        Value::Num(x) => format!("the number {x}"),
        Value::Str(s) => format!("the text \"{}\"", s.chars().take(24).collect::<String>()),
        Value::Bool(b) => format!("{b}"),
        Value::List(l) => format!("a list of {}", l.len()),
        Value::Fault(m) => format!("a fault ({m})"),
    }
}

/// Does a value fit a shape? The error names exactly where it does not.
pub fn fits(v: &Value, s: &J) -> Result<(), String> {
    let want = |what: &str| Err(format!("expected {what}, got {}", describe(v)));
    match s {
        J::String(t) => match (t.as_str(), v) {
            ("any", _) | ("number", Value::Num(_)) | ("text", Value::Str(_)) | ("bool", Value::Bool(_)) => Ok(()),
            ("number", _) => want("a number"),
            ("text", _) => want("text"),
            ("bool", _) => want("true or false"),
            _ => Ok(()),
        },
        J::Array(a) => match (a.first().and_then(J::as_str), v) {
            (Some("list"), Value::List(items)) => {
                for (i, item) in items.iter().enumerate() {
                    fits(item, &a[1]).map_err(|m| format!("item {i}: {m}"))?;
                }
                Ok(())
            }
            (Some("list"), _) => want("a list"),
            (Some("row"), Value::List(items)) if items.len() == a.len() - 1 => {
                for (item, field) in items.iter().zip(&a[1..]) {
                    fits(item, &field[1]).map_err(|m| format!("{}: {m}", field[0].as_str().unwrap_or("?")))?;
                }
                Ok(())
            }
            (Some("row"), _) => want(&format!("a row of {} ({})", a.len() - 1, a[1..].iter().filter_map(|f| f[0].as_str()).collect::<Vec<_>>().join(", "))),
            (Some("one"), Value::Str(t)) if a[1..].iter().any(|o| o.as_str() == Some(t)) => Ok(()),
            (Some("one"), _) => want(&format!("one of {}", a[1..].iter().filter_map(J::as_str).collect::<Vec<_>>().join(", "))),
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}
