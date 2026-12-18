//! From a reading to operations, and the kernel's check of them. The model only chooses among edits whose
//! effect can be stated; this turns the choice into patches on the one part, applies them on a copy of the
//! world, and looks at the result: did the part move, widen, change colour as the decision says? If the
//! kernel refuses the operations, or the result is not what was meant, there is no quick edit.
use crate::{AMOUNTS, COLOURS, KINDS, OTHER, Reading, SURE, model, slots};
use medium_kernel::{Ambient, Projection, World, apply_batch, layout::Measure, project_in};
use serde_json::{Value as J, json};

/// A checked edit, ready to commit.
#[derive(Clone, Debug)]
pub struct Quick {
    pub kind: &'static str,
    pub reading: Reading,
    /// What it does, in a few words, for the person.
    pub explain: String,
    pub ops: Vec<J>,
    /// Set when the result is valid but runs past the frame that held the part before.
    pub warn: Option<String>,
    /// True when the part is no longer there to keep working on (hidden or removed).
    pub gone: bool,
}

/// No quick edit: the model read something else or was not sure, or the edit does not apply to this part.
#[derive(Clone, Debug)]
pub struct Pass {
    pub kind: &'static str,
    pub sure: f32,
    pub why: String,
}

fn num(v: f64) -> J {
    let r = (v * 2.0).round() / 2.0;
    if r.fract() == 0.0 { json!(r as i64) } else { json!(r) }
}
fn show(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") }
}

/// The part's box in the space's own coordinates.
fn boxed(p: &Projection, e: usize) -> [f64; 4] {
    let (s, ox, oy) = p.placement(e);
    let (x, y, w, h) = p.geom(e);
    [ox + x * s, oy + y * s, w * s, h * s]
}
fn inside(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] >= b[0] - 1.0 && a[1] >= b[1] - 1.0 && a[0] + a[2] <= b[0] + b[2] + 1.0 && a[1] + a[3] <= b[1] + b[3] + 1.0
}

/// Reads the sentence and, when it is one of the quick edits and the kernel agrees, returns the edit.
pub fn propose(world: &World, space: &str, id: &str, sentence: &str, measure: &dyn Measure, amb: &Ambient) -> Result<Quick, Pass> {
    let r = model().read(sentence);
    let kind = KINDS[r.kind];
    let pass = |why: &str| Pass { kind, sure: r.sure, why: why.to_string() };
    if r.kind == OTHER {
        return Err(pass("this is more than a quick edit"));
    }
    if r.sure < SURE {
        return Err(pass("not sure enough of what is meant"));
    }
    let nodes = world.space(space).map_err(|_| pass("no such space"))?;
    let p = project_in(nodes, &world.library, 0.0, measure, amb).map_err(|_| pass("the space does not project"))?;
    // a copy made by a repeated group is changed through what it was copied from
    let stored = if nodes.contains_key(id) { id.to_string() } else { id.rsplit_once('.').filter(|(a, n)| nodes.contains_key(*a) && n.parse::<usize>().is_ok()).map(|(a, _)| a.to_string()).ok_or_else(|| pass("the part is not stored under this name"))? };
    let seen = if p.index.contains_key(id) { id.to_string() } else { format!("{id}.0") };
    let Some(&e) = p.index.get(&seen) else { return Err(pass("the part is not on screen")) };
    let node = &nodes[&stored];
    let what = node["kind"].as_str().unwrap_or("");
    let sl = slots(sentence);
    let parent = node["in"].as_str().and_then(|g| nodes.get(g));
    let laid_out = parent.is_some_and(|g| g.get("layout").is_some()) && node.get("over").is_none();

    // the text this is about: the part itself, or the only text inside it
    let text_part = || -> Option<String> {
        if what == "text" {
            return Some(stored.clone());
        }
        let mut found: Vec<&String> = vec![];
        let mut frontier = vec![stored.as_str()];
        while let Some(g) = frontier.pop() {
            for (k, n) in nodes.iter().filter(|(_, n)| n["in"] == g) {
                if n["kind"] == "text" { found.push(k) } else { frontier.push(k) }
            }
        }
        (found.len() == 1).then(|| found[0].clone())
    };
    // a field's number as stored; None when it is computed from something else
    let stored_num = |n: &J, field: &str, default: f64| -> Option<f64> {
        match n.get(field) {
            None | Some(J::Null) => Some(default),
            Some(J::Number(v)) => v.as_f64(),
            _ => None,
        }
    };
    let step = |small: f64, usual: f64, large: f64| [usual, small, large][r.amount];
    // a relative change of a number: by the number in the sentence, by a factor, or by the amount read
    let change = |cur: f64, up: bool, small: f64, usual: f64, large: f64, proportional: bool| -> f64 {
        let sign = if up { 1.0 } else { -1.0 };
        match (sl.number, sl.factor) {
            (Some((v, false, true)), _) => v,
            (Some((v, true, true)), _) => cur * v / 100.0,
            (Some((v, true, false)), _) => cur * (1.0 + sign * v / 100.0),
            (Some((v, false, false)), _) => cur + sign * v,
            (None, Some(f)) => cur * if up == (f >= 1.0) { f } else { 1.0 / f },
            _ if proportional => cur * (1.0 + sign * step(small, usual, large)).max(0.05),
            _ => cur + sign * step(small, usual, large),
        }
    };
    let patch = |target: &str, fields: J| json!({"op": "patch", "space": space, "id": target, "fields": fields});
    let (gx, gy, gw, gh) = p.geom(e);
    let _ = (gx, gy);

    let (ops, explain): (Vec<J>, String) = match kind {
        "move_left" | "move_right" | "move_up" | "move_down" => {
            if laid_out {
                return Err(pass("its place comes from the layout around it"));
            }
            let (field, up) = match kind { "move_left" => ("x", false), "move_right" => ("x", true), "move_up" => ("y", false), _ => ("y", true) };
            let cur = stored_num(node, field, 0.0).ok_or_else(|| pass("its position is computed"))?;
            let by = match sl.number { Some((v, false, _)) => v, Some((v, true, _)) => (if field == "x" { gw } else { gh }) * v / 100.0, None => step(8.0, 24.0, 80.0) };
            let next = cur + if up { by } else { -by };
            (vec![patch(&stored, json!({field: num(next)}))], format!("Moves {} {}", show(by), &kind[5..]))
        }
        "wider" | "narrower" | "taller" | "shorter" => {
            let (field, cur, name) = if matches!(kind, "wider" | "narrower") { ("w", gw, "Width") } else { ("h", gh, "Height") };
            if stored_num(node, field, cur).is_none() {
                return Err(pass("its size is computed"));
            }
            let next = change(cur, matches!(kind, "wider" | "taller"), 0.1, 0.25, 0.6, true).max(4.0).round();
            (vec![patch(&stored, json!({field: num(next)}))], format!("{name} {} → {}", show(cur), show(next)))
        }
        "bigger" | "smaller" => {
            let up = kind == "bigger";
            if matches!(what, "text" | "icon") {
                let cur = stored_num(node, "size", if what == "text" { 16.0 } else { 20.0 }).ok_or_else(|| pass("its size is computed"))?;
                let next = change(cur, up, 0.08, 0.16, 0.5, true);
                let next = if (next - cur).abs() < 1.0 { cur + if up { 1.0 } else { -1.0 } } else { next }.clamp(10.0, 160.0);
                let next = (next * 2.0).round() / 2.0;
                (vec![patch(&stored, json!({"size": num(next)}))], format!("Size {} → {}", show(cur), show(next)))
            } else {
                if stored_num(node, "w", gw).is_none() || stored_num(node, "h", gh).is_none() {
                    return Err(pass("its size is computed"));
                }
                let (w, h) = (change(gw, up, 0.1, 0.25, 0.6, true).max(4.0).round(), change(gh, up, 0.1, 0.25, 0.6, true).max(4.0).round());
                (vec![patch(&stored, json!({"w": num(w), "h": num(h)}))], format!("{} × {} → {} × {}", show(gw), show(gh), show(w), show(h)))
            }
        }
        "colour" => {
            let (value, name): (J, String) = match (&sl.hex, COLOURS[r.colour]) {
                (Some(h), _) => (json!(h), h.clone()),
                (None, "none") => return Err(pass("no colour was named")),
                (None, "white") => (json!("#ffffff"), "white".into()),
                (None, "black") => (json!("#000000"), "black".into()),
                (None, c) => (json!([c]), ["red", "green", "blue", "the accent colour", "amber", "grey"][r.colour - 1].to_string()),
            };
            let field = if matches!(what, "text" | "icon" | "line") || (node.get("fill").is_none() && node.get("color").is_some() && what != "group") { "color" } else { "fill" };
            // a colour that answers the pointer keeps doing so: only what it is at rest changes
            fn rest(cur: &J, value: &J) -> J {
                match cur.as_array() {
                    Some(a) if a.len() == 4 && a[0] == "if" => json!(["if", a[1], a[2], rest(&a[3], value)]),
                    _ => value.clone(),
                }
            }
            (vec![patch(&stored, json!({field: rest(&node[field], &value)}))], format!("Colour: {name}"))
        }
        "text" => {
            let target = text_part().ok_or_else(|| pass("there is not one text here to change"))?;
            if !nodes[&target]["text"].is_string() {
                return Err(pass("what it says comes from the data"));
            }
            let words = sl.quoted.clone().or(sl.tail.clone()).filter(|w| !w.trim().is_empty()).ok_or_else(|| pass("the new words are not given"))?;
            let brief: String = words.chars().take(40).collect();
            (vec![patch(&target, json!({"text": words}))], format!("Says “{brief}”"))
        }
        "bolder" | "lighter" => {
            let target = text_part().ok_or_else(|| pass("there is not one text here"))?;
            let cur = stored_num(&nodes[&target], "weight", 400.0).ok_or_else(|| pass("its weight is computed"))?;
            let next = match sl.number {
                Some((v, false, _)) if v >= 100.0 => v,
                _ => cur + if kind == "bolder" { step(100.0, 200.0, 300.0) } else { -step(100.0, 200.0, 300.0) },
            };
            let next = ((next / 100.0).round() * 100.0).clamp(100.0, 900.0);
            (vec![patch(&target, json!({"weight": num(next)}))], format!("Weight {} → {}", show(cur), show(next)))
        }
        "rounder" | "sharper" => {
            if matches!(what, "text" | "icon" | "line") {
                return Err(pass("it has no corners"));
            }
            let cur = stored_num(node, "radius", 0.0).ok_or_else(|| pass("its corners are computed"))?;
            let next = if kind == "sharper" && r.amount == 0 && sl.number.is_none() && cur <= 6.0 { 0.0 } else { change(cur, kind == "rounder", 3.0, 6.0, 16.0, false).max(0.0) };
            (vec![patch(&stored, json!({"radius": num(next)}))], format!("Corners {} → {}", show(cur), show(next)))
        }
        "fainter" | "solider" => {
            let cur = stored_num(node, "opacity", 1.0).ok_or_else(|| pass("its opacity is computed"))?;
            let next = match sl.number {
                Some((v, _, true)) => if v > 1.0 { v / 100.0 } else { v },
                Some((v, _, false)) => cur + (if kind == "solider" { 1.0 } else { -1.0 }) * if v > 1.0 { v / 100.0 } else { v },
                None => cur + (if kind == "solider" { 1.0 } else { -1.0 }) * step(0.1, 0.2, 0.45),
            }
            .clamp(0.05, 1.0);
            let next = (next * 100.0).round() / 100.0;
            (vec![patch(&stored, json!({"opacity": next}))], format!("Opacity {} → {}", show(cur), next))
        }
        "pad_more" | "pad_less" | "gap_more" | "gap_less" => {
            let (field, name) = if kind.starts_with("pad") { ("pad", "Padding") } else { ("gap", "Gap") };
            if what != "group" || (field == "gap" && node.get("layout").is_none()) {
                return Err(pass("only a group holding things has this"));
            }
            let cur = stored_num(node, field, 0.0).ok_or_else(|| pass("it is computed"))?;
            let next = change(cur, kind.ends_with("more"), 2.0, 4.0, 12.0, false).max(0.0);
            (vec![patch(&stored, json!({field: num(next)}))], format!("{name} {} → {}", show(cur), show(next)))
        }
        "align_left" | "align_center" | "align_right" => {
            let target = text_part().ok_or_else(|| pass("there is not one text here"))?;
            let side = &kind[6..];
            (vec![patch(&target, json!({"align": side}))], format!("Text aligned {side}"))
        }
        "hide" => {
            if node.get("show").is_some_and(|s| !s.is_boolean()) {
                return Err(pass("when it shows is already decided by the data"));
            }
            (vec![patch(&stored, json!({"show": false}))], "Hidden".into())
        }
        "delete" => {
            let within = nodes.iter().filter(|(_, n)| n["in"] == stored.as_str()).count();
            (vec![json!({"op": "delete", "space": space, "id": stored, "tree": true})], if within > 0 { "Removed, with what is inside it".into() } else { "Removed".into() })
        }
        _ => return Err(pass("this is more than a quick edit")),
    };
    let _ = AMOUNTS;

    // the kernel's word: the operations apply, the space still projects, and the part did what was meant
    let (next, _) = apply_batch(world, &ops).map_err(|rj| pass(&rj.message))?;
    let after_nodes = next.space(space).map_err(|_| pass("the space is gone"))?;
    let q = project_in(after_nodes, &next.library, 0.0, measure, amb).map_err(|rj| pass(&rj.message))?;
    let before = boxed(&p, e);
    let gone = matches!(kind, "hide" | "delete");
    let mut warn = None;
    match q.index.get(&seen) {
        None if kind == "delete" => {}
        None => return Err(pass("the part would disappear")),
        Some(_) if kind == "delete" => return Err(pass("it could not be removed")),
        Some(&e2) => {
            let after = boxed(&q, e2);
            let grew = |i: usize| after[i] - before[i];
            let done = match kind {
                "move_left" => grew(0) < -0.4,
                "move_right" => grew(0) > 0.4,
                "move_up" => grew(1) < -0.4,
                "move_down" => grew(1) > 0.4,
                "wider" | "narrower" | "taller" | "shorter" | "bigger" | "smaller" if sl.number.is_some_and(|n| n.2) => before != after || p.row(&seen) != q.row(&seen),
                "wider" => grew(2) > 0.4,
                "narrower" => grew(2) < -0.4,
                "taller" => grew(3) > 0.4,
                "shorter" => grew(3) < -0.4,
                "bigger" => grew(2) > 0.4 || grew(3) > 0.4,
                "smaller" => grew(2) < -0.4 || grew(3) < -0.4,
                "hide" => q.hidden(e2),
                _ => {
                    // a change of look: some part of the projection is different from before
                    ops.iter().filter_map(|o| o["id"].as_str()).any(|t| {
                        let name = if q.index.contains_key(t) { t.to_string() } else { format!("{t}.0") };
                        p.row(&name) != q.row(&name)
                    })
                }
            };
            if !done {
                return Err(pass("it would change nothing here: something else decides this"));
            }
            if !gone {
                let frame = [0.0, 0.0, q.window[0], q.window[1]];
                if inside(before, frame) && !inside(after, frame) {
                    warn = Some("runs past the edge of the window".to_string());
                } else if let (Some(g1), Some(g2)) = (p.parent[e], q.parent[e2]) {
                    if inside(before, boxed(&p, g1)) && !inside(after, boxed(&q, g2)) {
                        warn = Some("runs past what holds it".to_string());
                    }
                }
            }
        }
    }
    Ok(Quick { kind, reading: r, explain, ops, warn, gone })
}
