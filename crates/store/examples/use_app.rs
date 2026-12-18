//! Uses a built application the way a person does, without a window: lists what is on the screen, presses a
//! control that is showing, types into a box that is showing. What is hidden cannot be pressed.
//!
//!     cargo run --release -p medium-store --example use_app WORLD.db SPACE screen
//!     cargo run --release -p medium-store --example use_app WORLD.db SPACE press ID
//!     cargo run --release -p medium-store --example use_app WORLD.db SPACE type ID "text"
//!
//! The graders in `evals/` work through it (`evals/grade.py`).
use medium_kernel::{Ambient, Projection, describe_action, project_in};
use medium_render::Fonts;
use medium_store::{HUMAN, Store};
use serde_json::{Value as J, json};
use std::collections::HashSet;

fn view(store: &Store, space: &str, fonts: &Fonts) -> Result<Projection, String> {
    let (_, w) = store.read().map_err(|e| e.message)?;
    let amb = Ambient { window: [1280.0, 800.0], ..Ambient::default() };
    project_in(w.space(space).map_err(|e| e.message)?, &w.library, 0.0, fonts, &amb).map_err(|e| e.message)
}

/// The words a person reads inside an entity.
fn words(p: &Projection, e: usize, out: &mut Vec<String>, depth: usize) {
    if p.hidden(e) || depth > 12 {
        return;
    }
    if p.kind(e) == "text" {
        out.extend(p.text(e, "text").filter(|t| !t.trim().is_empty()));
    } else if p.kind(e) == "icon" && out.is_empty() {
        out.extend(p.text(e, "name").map(|n| format!("({n} icon)")));
    }
    if p.kind(e) == "group" {
        p.members(e).for_each(|m| words(p, m, out, depth + 1));
    }
}

/// One line for everything showing, top to bottom, left to right: plain text, controls and boxes to type in.
fn lines(p: &Projection) -> Vec<String> {
    let mut rows: Vec<(i64, i64, String)> = vec![];
    for e in 0..p.ids.len() {
        if p.hidden(e) || matches!(p.kind(e), "state" | "worker" | "") {
            continue;
        }
        let Some(b) = p.bounds(e) else { continue };
        let at = |s: String| ((b[1] / 6.0).round() as i64, b[0].round() as i64, s);
        let id = &p.ids[e];
        let mut said = vec![];
        words(p, e, &mut said, 0);
        let said = said.join(" · ").chars().take(160).collect::<String>();
        // a box is typed into through its text, wherever in the box a person clicks
        if p.edits[e] {
            rows.push(at(format!("[{id}] TYPE HERE, now \"{}\"", p.text(e, "text").unwrap_or_default())));
        }
        if p.acts(e) {
            let does = p.action(e).map(|a| describe_action(&a)).unwrap_or_default();
            rows.push(at(format!("[{id}] PRESS \"{said}\" ({})", does.chars().take(80).collect::<String>())));
        } else if p.kind(e) == "text" && !p.edits[e] {
            // the words of a control are told with the control
            let mut up = p.parent[e];
            let mut inside = false;
            while let Some(g) = up {
                inside |= p.acts(g);
                up = p.parent[g];
            }
            if !inside && !said.is_empty() {
                rows.push(at(said));
            }
        }
    }
    rows.sort();
    rows.into_iter().map(|r| r.2).collect()
}

/// What typing into a text does: it runs the text's behaviour, or stores the words in the state it names
/// (as a number where the state holds one), as the window does.
fn typed(p: &Projection, store: &Store, space: &str, id: &str, text: &str) -> Result<J, String> {
    let Some(target) = p.node(id).and_then(|n| n["edit"].as_str().map(str::to_string)) else { return Ok(json!({"op": "activate", "space": space, "id": id, "typed": text})) };
    let (_, w) = store.read().map_err(|e| e.message)?;
    let number = w.space(space).map_err(|e| e.message)?.get(&target).is_some_and(|n| n["value"].is_number()) || p.node(&target).is_some_and(|n| n["value"].is_number());
    let value = match text.trim().replace(',', "").parse::<f64>() {
        Ok(x) if number => json!(x),
        _ if number => return Err("That field holds a number.".into()),
        _ => json!(text),
    };
    Ok(json!({"op": "patch", "space": space, "id": target, "fields": {"value": value}, "hold": true}))
}

fn run() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [file, space, verb, rest @ ..] = a.as_slice() else { return Err("WORLD.db SPACE screen | press ID | type ID TEXT".into()) };
    if !std::path::Path::new(file).exists() {
        return Err(format!("there is no world at {file}"));
    }
    let mut store = Store::open(std::path::Path::new(file), None).map_err(|e| e.message)?;
    let fonts = Fonts::system();
    let p = view(&store, space, &fonts)?;
    let before = lines(&p);
    let op = match (verb.as_str(), rest) {
        ("screen", _) => {
            println!("{}", before.join("\n"));
            return Ok(());
        }
        ("press", [id]) => json!({"op": "activate", "space": space, "id": id}),
        ("type", [id, text]) => typed(&p, &store, space, id, text)?,
        _ => return Err("screen | press ID | type ID TEXT".into()),
    };
    let id = &rest[0];
    let e = *p.index.get(id).ok_or(format!("nothing called {id} is on this screen"))?;
    if p.hidden(e) {
        return Err(format!("{id} is not showing: a person could not reach it now"));
    }
    if verb == "press" && !p.acts(e) {
        return Err(format!("{id} is not a control: pressing it does nothing"));
    }
    if verb == "type" && !p.edits[e] {
        return Err(format!("{id} does not take typing"));
    }
    let base = store.head().map_err(|e| e.message)?;
    store.commit(&json!({"base": base, "author": HUMAN, "ops": [op]})).map_err(|e| format!("REFUSED by the engine: {}", e.message))?;
    let after = lines(&view(&store, space, &fonts)?);
    let (was, is): (HashSet<&String>, HashSet<&String>) = (before.iter().collect(), after.iter().collect());
    let gone: Vec<&String> = before.iter().filter(|l| !is.contains(l)).collect();
    let new: Vec<&String> = after.iter().filter(|l| !was.contains(l)).collect();
    if gone.is_empty() && new.is_empty() {
        println!("nothing on the screen changed");
    }
    gone.iter().take(12).for_each(|l| println!("- {l}"));
    if gone.len() > 12 {
        println!("- and {} more lines went away", gone.len() - 12);
    }
    new.iter().take(120).for_each(|l| println!("+ {l}"));
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        println!("{e}");
        std::process::exit(1);
    }
}
