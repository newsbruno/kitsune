//! Runtime values. A fault is an ordinary value: it flows to dependents and heals when inputs change.
use serde_json::{Value as J, json};
use std::sync::Arc;

/// Text and lists are shared, not copied: reading a list of ten thousand records costs the same as reading a number.
#[derive(Clone, Debug)]
pub enum Value {
    Num(f64),
    Str(Arc<str>),
    Bool(bool),
    List(Arc<Vec<Value>>),
    Fault(Arc<str>),
}

impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Str(a), Value::Str(b)) | (Value::Fault(a), Value::Fault(b)) => Arc::ptr_eq(a, b) || a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::List(a), Value::List(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }
}

impl Value {
    pub fn str(s: impl Into<Arc<str>>) -> Value {
        Value::Str(s.into())
    }
    pub fn list(l: Vec<Value>) -> Value {
        Value::List(Arc::new(l))
    }
    pub fn fault(m: impl Into<Arc<str>>) -> Value {
        Value::Fault(m.into())
    }
    pub fn is_fault(&self) -> bool {
        matches!(self, Value::Fault(_))
    }
    pub fn num(&self) -> Option<f64> {
        if let Value::Num(x) = self { Some(*x) } else { None }
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Num(x) => *x != 0.0,
            Value::Bool(b) => *b,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.is_empty(),
            Value::Fault(_) => false,
        }
    }
    /// Text form used by `cat` and by text entities. Whole numbers print without a decimal point.
    pub fn text(&self) -> String {
        match self {
            Value::Num(x) => format!("{x}"),
            Value::Str(s) => s.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::List(l) => l.iter().map(Value::text).collect::<Vec<_>>().join(", "),
            Value::Fault(m) => format!("⚠ {m}"),
        }
    }
    pub fn to_json(&self) -> J {
        match self {
            Value::Num(x) if x.fract() == 0.0 && x.abs() < 9.0e15 => J::from(*x as i64),
            Value::Num(x) => serde_json::Number::from_f64(*x).map(J::Number).unwrap_or(J::Null),
            Value::Str(s) => J::String(s.to_string()),
            Value::Bool(b) => J::Bool(*b),
            Value::List(l) => J::Array(l.iter().map(Value::to_json).collect()),
            Value::Fault(m) => json!({ "fault": **m }),
        }
    }
    /// Stored-literal form: what an action writes back into a field.
    pub fn to_literal(&self) -> Option<J> {
        match self {
            Value::List(l) => {
                let mut out = vec![J::String("list".into())];
                for v in l.iter() {
                    out.push(v.to_literal()?);
                }
                Some(J::Array(out))
            }
            Value::Fault(_) => None,
            other => Some(other.to_json()),
        }
    }
}
