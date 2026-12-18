//! Static vector projection of one space at one moment. Formulas, actions and history are not carried.
use crate::{Projection, Value};
use std::fmt::Write;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn export(p: &Projection) -> String {
    let mut out = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 900 540\"><rect width=\"100%\" height=\"100%\" fill=\"#101614\"/>");
    for (e, id) in p.ids.iter().enumerate() {
        let kind = p.kind(e);
        if kind == "state" || p.rows[e].iter().any(|(k, v)| v.is_fault() && *k != "text" && *k != "value" && *k != "label") {
            continue;
        }
        let (x, y, w, h) = (p.num(e, "x", 0.0), p.num(e, "y", 0.0), p.num(e, "w", 0.0), p.num(e, "h", 0.0));
        let color = p.text(e, "color").unwrap_or_else(|| "#ffffff".into());
        let opacity = p.num(e, "opacity", 1.0);
        let common = format!("id=\"{}\" opacity=\"{opacity}\"", esc(id));
        let _ = match kind {
            "line" => write!(out, "<line {common} x1=\"{x}\" y1=\"{y}\" x2=\"{}\" y2=\"{}\" stroke=\"{color}\" stroke-width=\"{}\"/>", x + w, y + h, p.num(e, "width", 1.0)),
            "ellipse" => write!(out, "<ellipse {common} cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{color}\"/>", x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0),
            "rect" => write!(out, "<rect {common} x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"{color}\"/>"),
            "path" => {
                let mut pts = String::new();
                if let Some(Value::List(l)) = p.rows[e].iter().find(|(k, _)| *k == "points").map(|(_, v)| v) {
                    for pt in l.iter() {
                        if let Value::List(xy) = pt {
                            let _ = write!(pts, "{},{} ", x + xy[0].num().unwrap_or(0.0), y + xy[1].num().unwrap_or(0.0));
                        }
                    }
                }
                let closed = matches!(p.rows[e].iter().find(|(k, _)| *k == "closed"), Some((_, Value::Bool(true))));
                let fill = p.text(e, "fill").unwrap_or_else(|| "none".into());
                write!(out, "<{} {common} points=\"{}\" fill=\"{fill}\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>", if closed { "polygon" } else { "polyline" }, pts.trim_end(), p.num(e, "width", 1.0))
            }
            _ => write!(out, "<text {common} x=\"{x}\" y=\"{y}\" fill=\"{color}\" font-family=\"sans-serif\" font-size=\"{}\" dominant-baseline=\"text-before-edge\">{}</text>", p.num(e, "size", 16.0), esc(&p.text(e, "text").unwrap_or_default())),
        };
    }
    out.push_str("</svg>");
    out
}
