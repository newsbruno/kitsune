//! The kernel as a teacher. Makes episodes for a small network to learn from: a 64 x 64 world of a few
//! coloured objects, changed one instruction at a time (create, move, resize, click, delete, recolour).
//! Every next state is computed by the real kernel and drawn by the real renderer's commands, so the
//! examples are exact. Nothing here touches a stored world.
use super::*;
use medium_kernel::{World, apply_batch};

pub const SIDE: usize = 64;
pub const CHANNELS: [&str; 6] = ["r", "g", "b", "object", "clickable", "on"];
pub const INSTRUCTION: [&str; 18] = ["create", "move", "resize", "click", "delete", "recolour", "px", "py", "dx", "dy", "dw", "dh", "c0", "c1", "c2", "c3", "c4", "c5"];
/// Each colour as it rests and as it shows when its object is switched on.
const PALETTE: [(&str, &str); 6] = [("#3b6fd9", "#9dbcff"), ("#d9603b", "#ffb39d"), ("#3bb273", "#a6efc8"), ("#a35fd6", "#dcb8ff"), ("#d6b23b", "#ffe9a0"), ("#3bb8c9", "#a8f0fa")];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// A whole number from lo to hi, both included.
    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1).max(1) as u64) as i64
    }
}

#[derive(Clone)]
struct Obj {
    id: usize,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    colour: usize,
}

fn fill(c: usize, id: usize) -> J {
    json!(["if", ["@", format!("s{id}"), "value"], PALETTE[c].1, PALETTE[c].0])
}

/// The state as the network sees it: for each cell, the colour drawn there and whether an object is
/// there, answers a click, and is switched on. Read from the renderer's own commands, in its own order.
fn grid(w: &World, fonts: &medium_render::Fonts) -> Result<Vec<u8>, Reject> {
    let p = medium_kernel::project_in(w.space("t")?, &w.library, 0.0, fonts, &medium_kernel::Ambient { window: [SIDE as f64, SIDE as f64], hover: None, pressed: None, focus: None })?;
    let cmds = medium_render::commands_for(w, "t", &p, 0.0, fonts, 1, 1.0);
    let mut g = vec![0u8; CHANNELS.len() * SIDE * SIDE];
    let nodes = w.space("t")?;
    for c in &cmds {
        let medium_render::Cmd::Draw(item) = c else { continue };
        let (Some(id), Some(medium_render::Paint::Solid(rgba))) = (item.source.strip_prefix("t/o"), &item.fill) else { continue };
        let on = nodes.get(&format!("s{id}")).is_some_and(|s| s["value"] == true);
        let b = item.bounds;
        for y in 0..SIDE {
            for x in 0..SIDE {
                if b.contains(kurbo::Point::new(x as f64 + 0.5, y as f64 + 0.5)) {
                    let i = y * SIDE + x;
                    for k in 0..3 {
                        g[k * SIDE * SIDE + i] = rgba[k];
                    }
                    g[3 * SIDE * SIDE + i] = 255;
                    g[4 * SIDE * SIDE + i] = 255;
                    g[5 * SIDE * SIDE + i] = if on { 255 } else { 0 };
                }
            }
        }
    }
    Ok(g)
}

/// The object on top at a cell: the one created last among those that cover it (creation order is draw order).
fn top(objs: &[Obj], x: i64, y: i64) -> Option<usize> {
    objs.iter().rposition(|o| x >= o.x && x < o.x + o.w && y >= o.y && y < o.y + o.h)
}

/// A cell where object `k` is the one on top, if it shows anywhere.
fn visible_cell(objs: &[Obj], k: usize, rng: &mut Rng) -> Option<(i64, i64)> {
    let o = &objs[k];
    for _ in 0..40 {
        let (x, y) = (rng.int(o.x, o.x + o.w - 1), rng.int(o.y, o.y + o.h - 1));
        if top(objs, x, y) == Some(k) {
            return Some((x, y));
        }
    }
    None
}

pub fn teach(a: &J) -> Result<String, Reject> {
    use std::io::Write;
    let episodes = a["episodes"].as_u64().unwrap_or(200).clamp(1, 20_000) as usize;
    let steps = a["steps"].as_u64().unwrap_or(8).clamp(1, 64) as usize;
    let mut rng = Rng(a["seed"].as_u64().unwrap_or(1).wrapping_mul(0x9E3779B97F4A7C15) | 1);
    let dir = PathBuf::from(a["out"].as_str().ok_or_else(|| usage("teach needs a folder: ./medium teach --episodes N --steps 8 --seed 1 --out DIR"))?);
    let io = |e: std::io::Error| Reject::new("io", e.to_string());
    std::fs::create_dir_all(&dir).map_err(io)?;
    let mut states = std::io::BufWriter::new(std::fs::File::create(dir.join("states.u8")).map_err(io)?);
    let mut instr = std::io::BufWriter::new(std::fs::File::create(dir.join("instructions.f32")).map_err(io)?);
    let fonts = medium_render::Fonts::system();
    let side = SIDE as i64;
    let mut counts = [0u64; 6];
    let mut unchanged = 0u64;
    for _ in 0..episodes {
        let mut world = apply_batch(&World::empty(), &[json!({"op": "space", "space": "t"})])?.0;
        let mut objs: Vec<Obj> = vec![];
        let mut made = 0usize;
        // an episode starts with zero to two objects already there
        let mut pending: Vec<usize> = (0..rng.int(0, 2)).map(|_| 0).collect();
        let mut before = None;
        let mut t = 0;
        while t < steps {
            let setting_up = !pending.is_empty();
            // which instruction: only those that make sense now
            let op = if setting_up { pending.pop().unwrap_or(0) } else if objs.is_empty() { 0 } else {
                loop {
                    let o = [0, 1, 1, 2, 2, 3, 3, 3, 4, 5][rng.int(0, 9) as usize];
                    if !(o == 0 && objs.len() >= 3) {
                        break o;
                    }
                }
            };
            let mut v = [0f32; 18];
            v[op] = 1.0;
            let mut ops: Vec<J> = vec![];
            let mut next = objs.clone();
            match op {
                0 => {
                    let (w, h) = (rng.int(6, 22), rng.int(6, 22));
                    let (x, y) = (rng.int(0, side - w), rng.int(0, side - h));
                    let c = rng.int(0, 5) as usize;
                    let id = made;
                    made += 1;
                    ops.push(json!({"op": "create", "space": "t", "id": format!("s{id}"), "node": {"kind": "state", "value": false}}));
                    ops.push(json!({"op": "create", "space": "t", "id": format!("o{id}"), "node": {"kind": "rect", "x": x, "y": y, "w": w, "h": h, "fill": fill(c, id), "action": ["set", format!("s{id}"), ["not", ["@", format!("s{id}"), "value"]]]}}));
                    next.push(Obj { id, x, y, w, h, colour: c });
                    (v[6], v[7], v[10], v[11], v[12 + c]) = (x as f32 / 64.0, y as f32 / 64.0, w as f32 / 64.0, h as f32 / 64.0, 1.0);
                }
                3 if rng.int(0, 3) == 0 => {
                    // a click that may land on nothing: then nothing may change
                    let (x, y) = (rng.int(0, side - 1), rng.int(0, side - 1));
                    (v[6], v[7]) = ((x as f32 + 0.5) / 64.0, (y as f32 + 0.5) / 64.0);
                    if let Some(k) = top(&objs, x, y) {
                        ops.push(json!({"op": "activate", "space": "t", "id": format!("o{}", objs[k].id)}));
                    }
                }
                _ => {
                    // the pointer picks the object, as a person's would: a cell where it is the one on top
                    let k = rng.int(0, objs.len() as i64 - 1) as usize;
                    let Some((px, py)) = visible_cell(&objs, k, &mut rng) else { continue };
                    (v[6], v[7]) = ((px as f32 + 0.5) / 64.0, (py as f32 + 0.5) / 64.0);
                    let o = objs[k].clone();
                    let name = format!("o{}", o.id);
                    match op {
                        1 => {
                            let (x, y) = ((o.x + rng.int(-16, 16)).clamp(0, side - o.w), (o.y + rng.int(-16, 16)).clamp(0, side - o.h));
                            (v[8], v[9]) = ((x - o.x) as f32 / 64.0, (y - o.y) as f32 / 64.0);
                            ops.push(json!({"op": "patch", "space": "t", "id": name, "fields": {"x": x, "y": y}}));
                            (next[k].x, next[k].y) = (x, y);
                        }
                        2 => {
                            let (w, h) = ((o.w + rng.int(-8, 12)).clamp(4, side - o.x), (o.h + rng.int(-8, 12)).clamp(4, side - o.y));
                            (v[10], v[11]) = ((w - o.w) as f32 / 64.0, (h - o.h) as f32 / 64.0);
                            ops.push(json!({"op": "patch", "space": "t", "id": name, "fields": {"w": w, "h": h}}));
                            (next[k].w, next[k].h) = (w, h);
                        }
                        3 => ops.push(json!({"op": "activate", "space": "t", "id": name})),
                        4 => {
                            ops.push(json!({"op": "delete", "space": "t", "id": name}));
                            ops.push(json!({"op": "delete", "space": "t", "id": format!("s{}", o.id)}));
                            next.remove(k);
                        }
                        _ => {
                            let c = (o.colour + rng.int(1, 5) as usize) % 6;
                            v[12 + c] = 1.0;
                            ops.push(json!({"op": "patch", "space": "t", "id": name, "fields": {"fill": fill(c, o.id)}}));
                            next[k].colour = c;
                        }
                    }
                }
            }
            // the first state of the episode is written once the setting up is over
            let b = match (setting_up, before.take()) {
                (true, _) => vec![],
                (false, Some(b)) => b,
                (false, None) => {
                    let g = grid(&world, &fonts)?;
                    states.write_all(&g).map_err(io)?;
                    g
                }
            };
            if !ops.is_empty() {
                world = apply_batch(&world, &ops)?.0;
            }
            objs = next;
            if setting_up {
                continue;
            }
            let after = grid(&world, &fonts)?;
            if after == b {
                unchanged += 1;
            }
            states.write_all(&after).map_err(io)?;
            for f in v {
                instr.write_all(&f.to_le_bytes()).map_err(io)?;
            }
            counts[op] += 1;
            before = Some(after);
            t += 1;
        }
    }
    states.flush().map_err(io)?;
    instr.flush().map_err(io)?;
    let meta = json!({"episodes": episodes, "steps": steps, "side": SIDE, "channels": CHANNELS, "instruction": INSTRUCTION, "palette": PALETTE.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>(),
        "states": "states.u8: episodes x (steps + 1) x channels x side x side, bytes", "instructions": "instructions.f32: episodes x steps x 18, little-endian floats",
        "counts": INSTRUCTION[..6].iter().zip(counts).map(|(n, c)| json!([n, c])).collect::<Vec<_>>(), "unchanged": unchanged});
    std::fs::write(dir.join("meta.json"), meta.to_string()).map_err(io)?;
    Ok(meta.to_string())
}
