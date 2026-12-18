//! Named business fields use the same scalar contracts as world states.
//! A reference adds a target type. Its existence is checked by the store.
use crate::{Reject, Value, is_ident, shape};
use serde_json::{Map, Value as J};

pub fn invalid(message: impl Into<String>) -> Reject {
    Reject::new("invalid_record", message)
}

pub fn name<'a>(obj: &'a J, key: &str) -> Result<&'a str, Reject> {
    obj[key].as_str().filter(|s| is_ident(s))
        .ok_or_else(|| invalid(format!("{key} must be an identifier")))
}

pub fn only(obj: &J, allowed: &[&str]) -> Result<(), Reject> {
    for key in obj.as_object().ok_or_else(|| invalid("expected an object"))?.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(invalid(format!("unexpected field {key}")));
        }
    }
    Ok(())
}

pub fn schema(fields: &J) -> Result<(), Reject> {
    let fields = fields.as_object().filter(|f| (1..=32).contains(&f.len()))
        .ok_or_else(|| invalid("a type needs 1 to 32 named fields"))?;
    for (key, spec) in fields {
        if !is_ident(key) || key == "id" || key == "version" {
            return Err(invalid(format!("invalid or reserved field {key}")));
        }
        if spec.is_object() {
            only(spec, &["ref", "optional"])?;
            name(spec, "ref")?;
            if spec.get("optional").is_some_and(|v| !v.is_boolean()) {
                return Err(invalid("optional must be a boolean"));
            }
        } else if matches!(spec.as_str(), Some("text" | "number" | "bool")) || spec[0] == "one" {
            shape::check(spec).map_err(invalid)?;
        } else {
            return Err(invalid(format!("unsupported field contract for {key}")));
        }
    }
    Ok(())
}

pub fn check_value(spec: &J, value: &J) -> Result<(), Reject> {
    if spec.is_object() {
        if (spec["optional"] == true && value.is_null()) || value.as_str().is_some_and(is_ident) {
            return Ok(());
        }
        return Err(invalid("expected a reference ID or an explicitly optional null"));
    }
    let scalar = match value {
        J::String(s) => Value::str(s.as_str()),
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => Value::Num(n.as_f64().ok_or_else(|| invalid("invalid number"))?),
        _ => return Err(invalid("expected a scalar field")),
    };
    shape::fits(&scalar, spec).map_err(invalid)
}

pub fn validate(fields: &Map<String, J>, body: &J) -> Result<(), Reject> {
    let values = body.as_object().ok_or_else(|| invalid("expected a fields object"))?;
    if fields.len() != values.len() || body.to_string().len() > 65536 {
        return Err(invalid("supply all declared fields, up to 64 KiB per record"));
    }
    for (key, spec) in fields {
        let value = values.get(key).ok_or_else(|| invalid(format!("missing field {key}")))?;
        check_value(spec, value).map_err(|err| err.at(key))?;
    }
    Ok(())
}
