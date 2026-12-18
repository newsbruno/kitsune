//! A space as a grid of cells, each holding more than its colour: which entity is on top there, what kind
//! it is, how deep it sits, and whether a click, a key or a drag does something at that spot. With it comes
//! a table of the entities seen: what each says, the data it reads and the data its action writes. The
//! picture is one projection of the state; this is another, shaped for a model to read.
use super::*;
use kurbo::Shape;

pub const CHANNELS: [&str; 11] = ["r", "g", "b", "entity", "kind", "depth", "clickable", "editable", "draggable", "scrolls", "text"];
const KINDS: [&str; 12] = ["group", "rect", "text", "path", "ellipse", "line", "dots", "image", "icon", "portal", "state", "worker"];

/// The entities an expression reads (`["@", id, ..]`) and the ones an action writes (set, append, put, remove).
fn refs(j: &J, reads: &mut Vec<String>, writes: &mut Vec<String>) {
    match j {
        J::Array(a) => {
            if let (Some(op), Some(name)) = (a.first().and_then(J::as_str), a.get(1).and_then(J::as_str)) {
                let into = match op { "@" => Some(&mut *reads), "set" | "append" | "put" | "remove" => Some(&mut *writes), _ => None };
                if let Some(list) = into {
                    let name = name.split('.').next().unwrap_or(name).to_string();
                    if !list.contains(&name) {
                        list.push(name);
                    }
                }
            }
            a.iter().for_each(|x| refs(x, reads, writes));
        }
        J::Object(o) => o.values().for_each(|x| refs(x, reads, writes)),
        _ => {}
    }
}

pub fn tensor(a: &J) -> Result<String, Reject> {
    let space = a["space"].as_str().ok_or_else(|| usage("tensor needs a space: ./medium tensor SPACE [--size 64] [--out FILE]"))?;
    let size = a["size"].as_u64().unwrap_or(64).clamp(8, 256) as usize;
    let store = open()?;
    let (rev, w) = store.read()?;
    let fonts = medium_render::Fonts::system();
    let win: Vec<f64> = a["window"].as_array().map(|l| l.iter().filter_map(J::as_f64).collect()).unwrap_or_default();
    let window = if win.len() == 2 { [win[0].clamp(200.0, 4000.0), win[1].clamp(200.0, 4000.0)] } else { [medium_render::FRAME.0, medium_render::FRAME.1] };
    let amb = medium_kernel::Ambient { window, hover: None, pressed: None, focus: None };
    let stored = w.space(space)?;
    let p = medium_kernel::project_in(stored, &w.library, 0.0, &fonts, &amb)?;
    let cmds = medium_render::commands_for(&w, space, &p, 0.0, &fonts, 1, 1.0);
    let nodes = &*p.nodes();
    let region = kurbo::Rect::new(0.0, 0.0, window[0], window[1]);
    // colour: a small picture, four pixels to a cell across, averaged over each cell
    let bg = medium_render::theme_in(&w, space, "bg", "#06141b");
    let pic = medium_render::decode_png(&medium_render::cpu::png_with(&cmds, region, (size * 4) as u16, bg, &pictures(&store)?)).ok_or_else(|| Reject::new("render", "the space could not be drawn"))?;
    let (cw, ch) = (window[0] / size as f64, window[1] / size as f64);
    let mut planes: Vec<Vec<i64>> = vec![vec![0; size * size]; CHANNELS.len()];
    planes[3] = vec![-1; size * size];
    let mut seen: Vec<usize> = vec![];
    let mut kinds: Vec<String> = KINDS.iter().map(|k| k.to_string()).collect();
    let prefix = format!("{space}/");
    for row in 0..size {
        for col in 0..size {
            let i = row * size + col;
            let (x0, x1) = ((col as u32 * pic.w) / size as u32, (((col + 1) as u32 * pic.w) / size as u32).max((col as u32 * pic.w) / size as u32 + 1).min(pic.w));
            let (y0, y1) = ((row as u32 * pic.h) / size as u32, (((row + 1) as u32 * pic.h) / size as u32).max((row as u32 * pic.h) / size as u32 + 1).min(pic.h));
            let (mut sum, mut n) = ([0u64; 3], 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let at = ((y * pic.w + x) * 4) as usize;
                    for c in 0..3 {
                        sum[c] += pic.rgba[at + c] as u64;
                    }
                    n += 1;
                }
            }
            for c in 0..3 {
                planes[c][i] = (sum[c] / n.max(1)) as i64;
            }
            // meaning: the entity drawn last under the middle of the cell, and what it and its groups do
            let at = kurbo::Point::new((col as f64 + 0.5) * cw, (row as f64 + 0.5) * ch);
            let Some(e) = medium_render::hit(&cmds, at, 0.0).and_then(|s| s.strip_prefix(&prefix)).and_then(|id| p.index.get(id).copied()) else { continue };
            let slot = seen.iter().position(|&x| x == e).unwrap_or_else(|| { seen.push(e); seen.len() - 1 });
            planes[3][i] = slot as i64;
            let kind = nodes.get(&p.ids[e]).and_then(|n| n["kind"].as_str()).unwrap_or("");
            planes[4][i] = 1 + kinds.iter().position(|k| k == kind).unwrap_or_else(|| { kinds.push(kind.to_string()); kinds.len() - 1 }) as i64;
            planes[10][i] = (kind == "text") as i64;
            let (mut up, mut depth) = (Some(e), 0);
            while let Some(x) = up {
                if let Some(n) = nodes.get(&p.ids[x]) {
                    for (plane, field) in [(6, "action"), (7, "edit"), (8, "drag"), (9, "scroll")] {
                        if n.get(field).is_some_and(|v| !v.is_null() && *v != json!(false)) {
                            planes[plane][i] = 1;
                        }
                    }
                }
                up = p.parent[x];
                depth += 1;
            }
            planes[5][i] = depth - 1;
        }
    }
    let entities: Vec<J> = seen.iter().map(|&e| {
        let id = &p.ids[e];
        let node = nodes.get(id).cloned().unwrap_or(J::Null);
        let (mut reads, mut writes) = (vec![], vec![]);
        refs(&node, &mut reads, &mut writes);
        let (s, ox, oy) = p.placement(e);
        let (x, y, bw, bh) = p.geom(e);
        let round = |v: f64| (v * 10.0).round() / 10.0;
        json!({"id": id, "kind": node["kind"], "in": p.parent[e].map(|x| p.ids[x].clone()), "box": [round(ox + x * s), round(oy + y * s), round(bw * s), round(bh * s)],
            "text": p.text(e, "text").map(|t| t.chars().take(80).collect::<String>()), "acts": node.get("action").is_some(), "reads": reads, "writes": writes})
    }).collect();
    let count = |plane: usize| planes[plane].iter().filter(|&&v| v > 0).count();
    let covered = planes[3].iter().filter(|&&v| v >= 0).count();
    let dir = db_path().parent().unwrap_or(std::path::Path::new(".")).join("tensor");
    let path = a["out"].as_str().map(PathBuf::from).unwrap_or_else(|| dir.join(format!("{space}-r{rev}.json")));
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    // a picture of the meaning, to look at: what answers a click, what takes typing, what is text, what is only there
    let cell = 8.0;
    let mut map = vec![];
    for i in 0..size * size {
        let c: [u8; 4] = if planes[7][i] > 0 { [122, 167, 232, 255] } else if planes[6][i] > 0 || planes[8][i] > 0 { [217, 128, 95, 255] } else if planes[10][i] > 0 { [222, 220, 214, 255] } else if planes[3][i] >= 0 { let v = (52 + 14 * planes[5][i].min(6)) as u8; [v, v, v, 255] } else { [24, 24, 24, 255] };
        let (col, row) = ((i % size) as f64, (i / size) as f64);
        map.push(medium_render::shape(kurbo::Rect::new(col * cell, row * cell, (col + 1.0) * cell - 1.0, (row + 1.0) * cell - 1.0).to_path(0.1), Some(medium_render::Paint::Solid(c)), None));
    }
    let side = size as f64 * cell;
    let map_path = path.with_extension("map.png");
    let body = json!({"space": space, "revision": rev, "size": [size, size], "frame": window, "cell": [cw, ch], "channels": CHANNELS, "kinds": kinds, "entities": entities, "planes": planes,
        "note": "planes[c][row * size + col]; entity is an index into entities (-1 where nothing is drawn); kind is 1 + an index into kinds (0 for nothing); the rest are 0 or 1, except depth and r g b (0 to 255)"});
    std::fs::write(&path, body.to_string()).and_then(|_| std::fs::write(&map_path, medium_render::cpu::png(&map, kurbo::Rect::new(0.0, 0.0, side, side), side as u16, [14, 14, 14, 255]))).map_err(|e| Reject::new("io", e.to_string()))?;
    Ok(json!({"revision": rev, "file": path.display().to_string(), "map": map_path.display().to_string(), "size": [size, size], "channels": CHANNELS, "entities": seen.len(),
        "cells": {"drawn": covered, "clickable": count(6), "editable": count(7), "draggable": count(8), "text": count(10)}}).to_string())
}

/// Writes the world's history as one transition a line (see medium_store::learn) and says what it wrote.
pub fn transitions(a: &J) -> Result<String, Reject> {
    use std::io::Write;
    let store = open()?;
    let head = store.head()?;
    let from = a["from"].as_i64().unwrap_or(1);
    let limit = a["limit"].as_i64().unwrap_or(i64::MAX);
    let states = a["states"] == true;
    let path = a["out"].as_str().map(PathBuf::from).unwrap_or_else(|| db_path().parent().unwrap_or(std::path::Path::new(".")).join("transitions.jsonl"));
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let io = |e: std::io::Error| Reject::new("io", e.to_string());
    let mut out = std::io::BufWriter::new(std::fs::File::create(&path).map_err(io)?);
    let only = a["space"].as_str();
    let (mut kinds, mut written, mut bytes) = (std::collections::BTreeMap::<String, u64>::new(), 0u64, 0u64);
    store.transitions(from, limit, states, &mut |t| {
        if only.is_some_and(|s| !t["spaces"].as_array().is_some_and(|l| l.iter().any(|x| x == s))) {
            return Ok(());
        }
        *kinds.entry(t["kind"].as_str().unwrap_or("").to_string()).or_default() += 1;
        let line = t.to_string();
        bytes += line.len() as u64 + 1;
        written += 1;
        writeln!(out, "{line}").map_err(io)
    })?;
    out.flush().map_err(io)?;
    Ok(json!({"revision": head, "file": path.display().to_string(), "transitions": written, "bytes": bytes, "kinds": kinds, "with_states": states,
        "each_line": "rev, at, author, by (person or agent), kind (interaction, edit, build), note, request (what a person had asked, for an agent's batch), ops, spaces, counts, changed {space/id: [before, after]}; with --states also before and after"}).to_string())
}
