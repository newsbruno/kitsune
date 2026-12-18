//! The world in a browser: `medium serve`.
//!
//! The window is one way in; this is another, for everyone else in the organisation. The engine draws each
//! screen itself and sends the picture, so a browser shows exactly what the window shows and needs nothing
//! installed: a page, an image, and the presses, typing and scrolling sent back. Each browser sits as its
//! own member, by a link an owner hands out (`medium invite ID`), so several people use and build in the
//! same world at once, each credited for what they do.
//!
//! It listens on this machine only unless started with `--lan`. A link is a key: whoever has it sits as
//! that member, and `medium invite ID --fresh` replaces it. Traffic is plain HTTP, so `--lan` is for a
//! network the organisation trusts, not for the open internet.
use crate::{db_path, open, pictures, usage};
use medium_kernel::{Ambient, Projection, Reject, World};
use medium_render::{FRAME, Fonts, commands_for, hit};
use medium_store::HUMAN;
use serde_json::{Value as J, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// What one browser tab is looking at. None of it is stored: like the window's own scrolling, it is the
/// person's view and not a change to the world.
#[derive(Clone, Default)]
struct Tab {
    space: String,
    scrolls: HashMap<String, f64>,
    /// The entity being typed into, and the state it writes ("" when the entity decides itself).
    focus: Option<(String, String)>,
    hover: Option<String>,
    size: (f64, f64),
    seen: Option<Instant>,
    /// Simulated time, as in the window: a space with `tick` behaviours is stepped in this tab's copy of the
    /// world only, from the revision it started at. Nothing is committed; any real change starts it again.
    sim: Option<(i64, World, Instant)>,
    /// Files attached to the next request, already saved on the machine that serves the world.
    files: Vec<std::path::PathBuf>,
    /// The person is typing a request into the home screen's prompt: its own hint is not drawn under theirs.
    composing: bool,
    /// Drawn in the light theme: the person's own choice, as in the window, and not a change to the world.
    light: bool,
}

/// Meridian's two families, served to the page: Instrument Sans for what helps a person move, Newsreader for
/// what they should remember. Both are under the SIL Open Font License.
const FONTS: &[(&str, &[u8])] = &[
    ("InstrumentSans-400.woff2", include_bytes!("../assets/fonts/InstrumentSans-400.woff2")),
    ("InstrumentSans-500.woff2", include_bytes!("../assets/fonts/InstrumentSans-500.woff2")),
    ("InstrumentSans-600.woff2", include_bytes!("../assets/fonts/InstrumentSans-600.woff2")),
    ("Newsreader-300.woff2", include_bytes!("../assets/fonts/Newsreader-300.woff2")),
    ("Newsreader-400.woff2", include_bytes!("../assets/fonts/Newsreader-400.woff2")),
    ("Newsreader-400-Italic.woff2", include_bytes!("../assets/fonts/Newsreader-400-Italic.woff2")),
    ("Newsreader-500.woff2", include_bytes!("../assets/fonts/Newsreader-500.woff2")),
];

fn tabs() -> &'static Mutex<HashMap<String, Tab>> {
    static T: OnceLock<Mutex<HashMap<String, Tab>>> = OnceLock::new();
    T.get_or_init(Default::default)
}
fn building() -> &'static Mutex<Option<std::process::Child>> {
    static B: OnceLock<Mutex<Option<std::process::Child>>> = OnceLock::new();
    B.get_or_init(Default::default)
}
/// Publishing an application to GitHub, per application: since when, and what the last attempt said.
fn publishing() -> &'static Mutex<HashMap<String, (Option<Instant>, String)>> {
    static P: OnceLock<Mutex<HashMap<String, (Option<Instant>, String)>>> = OnceLock::new();
    P.get_or_init(Default::default)
}
/// Where an application was published, when it has been.
fn published_url(space: &str) -> Option<String> {
    std::fs::read_to_string(crate::app_repo(space).join(".git").join("medium_url")).ok().map(|u| u.trim().to_string()).filter(|u| !u.is_empty())
}
/// An application that can be shared: any space but the home screen.
fn shareable(store: &medium_store::Store, space: &str) -> Result<(), Reject> {
    store.may("build")?;
    if space == "origin" || !store.read()?.1.spaces.contains_key(space) {
        return Err(Reject::new("unknown_entity", "That is not an application that can be shared."));
    }
    Ok(())
}
/// What the sharing card shows for an application, as this member may use it.
fn share_info(store: &medium_store::Store, world: &World, space: &str) -> J {
    let (working, said) = publishing().lock().ok().and_then(|p| p.get(space).cloned()).unwrap_or((None, String::new()));
    let card = world.space("origin").is_ok_and(|n| n.get(&format!("{space}_card")).is_some_and(|c| c["in"] == "apps"));
    json!({"space": space, "name": name_of(world, space), "url": published_url(space), "working": working.map(|t| t.elapsed().as_secs()),
        // how the last publish went is the owner's to read: it speaks of their GitHub
        "said": if store.may("manage").is_ok() { said } else { String::new() }, "github": store.may("manage").is_ok(), "delete": card && store.may("manage").is_ok()})
}

static OPEN: AtomicUsize = AtomicUsize::new(0);
static STARTED: OnceLock<Instant> = OnceLock::new();
/// At most this many requests at once: a waiting browser holds one each.
const MOST: usize = 48;

struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    cookie: Option<String>,
    /// The address the browser used to reach this server, for links it is given.
    host: String,
    /// The browser is on the machine that serves the world.
    local: bool,
    body: Vec<u8>,
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() && s.is_char_boundary(i + 1) && s.is_char_boundary(i + 3) => match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                Ok(v) => { out.push(v); i += 2; }
                Err(_) => out.push(b'%'),
            },
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn read_request(s: &mut TcpStream) -> Option<Request> {
    s.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        if buf.len() > 16 * 1024 {
            return None;
        }
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?.to_string());
    let (mut length, mut cookie, mut host) = (0usize, None, String::new());
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = v.trim().parse().ok()?,
            "host" => host = v.trim().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '[' | ']')).take(80).collect(),
            "cookie" => cookie = v.split(';').filter_map(|c| c.trim().strip_prefix("medium=")).next().map(str::to_string),
            _ => {}
        }
    }
    if length > if target.starts_with("/file") { 8 << 20 } else { 64 << 10 } {
        return None;
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < length {
        let n = s.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    let (path, q) = target.split_once('?').unwrap_or((&target, ""));
    let query = q.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), unescape(v))).collect();
    let local = s.peer_addr().is_ok_and(|a| a.ip().is_loopback());
    Some(Request { method, path: path.to_string(), query, cookie, host, local, body })
}

fn respond(s: &mut TcpStream, status: &str, kind: &str, extra: &str, body: &[u8]) {
    // nothing is kept by the browser unless the response says otherwise (the fonts do)
    let cache = if extra.contains("Cache-Control:") { "" } else { "Cache-Control: no-store\r\n" };
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{cache}X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{extra}Connection: close\r\n\r\n", body.len());
    let mut all = head.into_bytes();
    all.extend_from_slice(body);
    let _ = s.set_nodelay(true);
    let _ = s.write_all(&all);
    let _ = s.flush();
}
fn respond_json(s: &mut TcpStream, v: J) {
    respond(s, "200 OK", "application/json", "", v.to_string().as_bytes());
}

fn nice(name: &str) -> String {
    let mut c = name.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// What the window draws over the world and a browser shows as its own: who builds, what the agents
/// suggest for the space in view, and workers waiting to be allowed.
fn overlay(store: &medium_store::Store, space: &str) -> J {
    use medium_store::extra as x;
    if store.may("build").is_err() {
        return json!({});
    }
    let chosen = x::chosen_agent();
    let auto = x::auto_agent().map(|a| nice(&a)).unwrap_or_else(|| "none installed".into());
    let mut agents = vec![json!({"name": null, "label": "Auto", "about": format!("The quicker one here · now {auto}"), "installed": true, "on": chosen.is_none()})];
    for (name, installed, _) in x::known_agents() {
        agents.push(json!({"name": name, "label": nice(name), "about": if installed { "Builds what you ask" } else { "Not installed on the machine that serves this" }, "installed": installed, "on": chosen.as_deref() == Some(name)}));
    }
    let cards: Vec<J> = store.signals(true).into_iter().filter(|c| c.verb == "suggest" && c.space == space).filter_map(|c| {
        let b = c.shape?;
        Some(json!({"id": c.id, "by": c.author, "text": b["text"], "input": b["input"], "steps": b["steps"],
            "options": b["options"].as_array().map(|o| o.iter().map(|o| o["label"].clone()).collect::<Vec<_>>()).unwrap_or_default(),
            "fields": b["fields"].as_array().map(|f| f.iter().map(|f| json!({"name": f["name"], "label": f["label"], "hint": f["hint"], "secret": f["secret"] == true})).collect::<Vec<_>>()).unwrap_or_default()}))
    }).collect();
    let workers: Vec<J> = if store.may("manage").is_ok() {
        store.read().map(|(_, w)| medium_store::work::pending(store, &w).into_iter().filter(|p| p.2.is_none() && p.0.space == space).map(|(wr, c, _)| {
            let what = match c.mode.as_str() { "build" => format!("build the space “{}”", c.target), "folder" => "read, edit and run commands in a folder on the machine".to_string(), _ => "answer inside this application".to_string() };
            json!({"space": wr.space, "worker": wr.id, "text": format!("{} in {} wants to use {} to {what}", wr.id, wr.space, c.harness)})
        }).collect()).unwrap_or_default()
    } else {
        vec![]
    };
    // what an agent proposes and waits on someone to accept: this application's first, then the others'
    let world = store.read().map(|w| w.1).ok();
    let mut proposals: Vec<(bool, J)> = store.proposals("pending").unwrap_or_default().into_iter().map(|p| {
        let at = p.ops.iter().find_map(|o| o["space"].as_str()).unwrap_or(space).to_string();
        let name = world.as_ref().map(|w| name_of(w, &at)).unwrap_or_else(|| at.clone());
        let note: String = p.note.trim().chars().take(160).collect();
        let changes = p.ops.len();
        (at != space, json!({"id": p.id, "by": nice(&p.author), "note": note, "space": at, "name": name, "here": at == space, "changes": changes}))
    }).collect();
    proposals.sort_by_key(|p| p.0);
    let proposals: Vec<J> = proposals.into_iter().map(|p| p.1).take(6).collect();
    json!({"agent": chosen.map_or("Auto".to_string(), |a| nice(&a)), "agents": agents, "cards": cards, "workers": workers, "proposals": proposals})
}

/// A screen ready to draw and to be pressed: the drawing commands, what they were made from, and how the
/// browser's points map onto the space.
struct Scene {
    rev: i64,
    world: World,
    p: Projection,
    cmds: Vec<medium_render::Cmd>,
    /// The part of the space the browser shows, and browser points per space unit.
    region: kurbo::Rect,
    k: f64,
}

fn scene(store: &medium_store::Store, tab: &mut Tab, fonts: &Fonts) -> Result<Scene, Reject> {
    scene_at(store, tab, fonts, false)
}

fn scene_at(store: &medium_store::Store, tab: &mut Tab, fonts: &Fonts, step: bool) -> Result<Scene, Reject> {
    let (rev, mut world) = store.read()?;
    store.own_view(&mut world);
    store.view_as_member(&mut world);
    if tab.light {
        medium_render::lighten(&mut world);
    }
    let tickers: Vec<String> = world.space(&tab.space).map(|n| n.iter().filter(|(_, v)| v.get("tick").is_some()).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
    if tickers.is_empty() {
        tab.sim = None;
    } else {
        let (mut w, last) = match tab.sim.take() {
            Some((r, w, t)) if r == rev => (w, t),
            _ => (world, Instant::now()),
        };
        if step {
            let dt = last.elapsed().as_secs_f64();
            let ops: Vec<J> = tickers.iter().map(|id| json!({"op": "activate", "space": tab.space, "id": id, "tick": dt.min(0.1)})).collect();
            if let Ok((next, _)) = medium_kernel::apply_batch(&w, &ops) {
                w = next;
            }
            tab.sim = Some((rev, w.clone(), Instant::now()));
        } else {
            tab.sim = Some((rev, w.clone(), last));
        }
        world = w;
    }
    if tab.space == "origin" {
        // the home prompt says who builds, and its own hint is not drawn under what the person types
        let mut ops = vec![json!({"op": "patch", "space": "origin", "id": "ask_who", "fields": {"text": medium_store::extra::chosen_agent().map_or("Auto".to_string(), |a| nice(&a))}})];
        if tab.composing {
            ops.push(json!({"op": "patch", "space": "origin", "id": "ask_text", "fields": {"text": ""}}));
        }
        for op in ops {
            if let Ok((next, _)) = medium_kernel::apply_batch(&world, &[op]) {
                world = next;
            }
        }
    }
    if !world.spaces.contains_key(&tab.space) {
        tab.space = "origin".into();
        tab.scrolls.clear();
        tab.focus = None;
    }
    let (w, h) = (tab.size.0.clamp(200.0, 4000.0), tab.size.1.clamp(200.0, 4000.0));
    // as the window does: one unit to one point, shrunk only when the browser is smaller than the frame
    // the home screen lays itself out for the width it has, down to a phone's (560 points, shrunk to fit);
    // an application keeps its frame and is shrunk to show it
    let k = if tab.space == "origin" { (w / 560.0).min(1.0) } else { (w / FRAME.0).min(h / FRAME.1).min(1.0) };
    let amb = Ambient { window: [w / k, h / k], hover: tab.hover.clone(), pressed: None, focus: tab.focus.as_ref().map(|f| f.0.clone()) };
    let time = STARTED.get().map_or(0.0, |t| t.elapsed().as_secs_f64());
    let mut p = medium_kernel::project_in(world.space(&tab.space)?, &world.library, time, fonts, &amb)?;
    for (id, off) in &tab.scrolls {
        if let Some(&e) = p.index.get(id) {
            let room = (p.content_height(e) - p.geom(e).3).max(0.0);
            p.offsets.insert(e, off.clamp(0.0, room));
        }
    }
    let (region, k) = if p.uses_window {
        (kurbo::Rect::new(0.0, 0.0, w / k, h / k), k)
    } else {
        let k = (w / FRAME.0).min(h / FRAME.1);
        let (rw, rh) = (w / k, h / k);
        (kurbo::Rect::new((FRAME.0 - rw) / 2.0, (FRAME.1 - rh) / 2.0, (FRAME.0 + rw) / 2.0, (FRAME.1 + rh) / 2.0), k)
    };
    let cmds = commands_for(&world, &tab.space, &p, time, fonts, 2, 1.0);
    Ok(Scene { rev, world, p, cmds, region, k })
}

impl Scene {
    fn at(&self, x: f64, y: f64) -> Option<String> {
        let pt = kurbo::Point::new(self.region.x0 + x / self.k, self.region.y0 + y / self.k);
        hit(&self.cmds, pt, 3.0 / self.k).and_then(|s| s.split_once('/')).map(|(_, id)| id.to_string())
    }
    /// What a press at a point is a press on, as in the window: the thing under the pointer, or the nearest
    /// thing around it that does something; failing that, the one place to type in the box pressed.
    /// The words to ask with, when the place pressed is a part with the role "ask" (the home screen's
    /// prompt and its suggestions): the window opens its ask box there, a browser its bar.
    fn asks(&self, space: &str, x: f64, y: f64) -> Option<String> {
        let mut at = self.at(x, y)?;
        for _ in 0..8 {
            let n = self.node(space, &at)?;
            if n["role"] == "ask" {
                return Some(n["label"].as_str().unwrap_or("").to_string());
            }
            at = n["in"].as_str()?.to_string();
        }
        None
    }

    fn pressed(&self, space: &str, x: f64, y: f64) -> Option<String> {
        let id = self.at(x, y)?;
        let acts = |n: &J| n.get("action").is_some() || n.get("edit").is_some() || n["kind"] == "portal";
        let mut at = id.clone();
        for _ in 0..8 {
            let Some(n) = self.node(space, &at) else { break };
            if acts(&n) {
                return Some(at);
            }
            match n["in"].as_str() {
                Some(g) => at = g.to_string(),
                None => break,
            }
        }
        let mut g = self.p.index.get(&id).copied();
        for _ in 0..3 {
            let Some(at) = g else { break };
            if let Some(one) = self.p.sole_edit(at).filter(|_| self.p.kind(at) == "group") {
                return Some(self.p.ids[one].clone());
            }
            g = self.p.parent[at];
        }
        Some(id)
    }
    fn node(&self, space: &str, id: &str) -> Option<J> {
        self.p.node(id).or_else(|| self.world.space(space).ok()?.get(id).cloned())
    }
}

fn name_of(world: &World, space: &str) -> String {
    let t = world.space("origin").ok().and_then(|o| o.get(&format!("{space}_name"))).and_then(|n| n["text"].as_str()).unwrap_or("");
    match (space, t) {
        ("origin", _) => "Home".into(),
        ("company", _) => "Company".into(),
        (_, "") => space.to_string(),
        (_, t) => t.to_string(),
    }
}

/// What a press, a scroll, typed text or a request does. Mirrors the window (`press`, `scroll_at`,
/// `finish_edit` there), with the browser's own member as the one acting.
fn act(store: &mut medium_store::Store, tab: &mut Tab, o: &J, fonts: &Fonts, host: &str, local: bool) -> Result<J, Reject> {
    let kind = o["kind"].as_str().unwrap_or("");
    let (x, y) = (o["x"].as_f64().unwrap_or(-1.0), o["y"].as_f64().unwrap_or(-1.0));
    let space = tab.space.clone();
    let mut out = json!({"changed": false});
    match kind {
        "go" => {
            let to = o["space"].as_str().unwrap_or("origin");
            if store.read()?.1.spaces.contains_key(to) {
                *tab = Tab { space: to.to_string(), size: tab.size, files: std::mem::take(&mut tab.files), ..Default::default() };
                out["changed"] = json!(true);
            }
        }
        "hover" => {
            let sc = scene(store, tab, fonts)?;
            let id = sc.at(x, y);
            let live = sc.pressed(&space, x, y).as_ref().and_then(|i| sc.node(&space, i)).is_some_and(|n| n.get("action").is_some() || n.get("edit").is_some() || n["kind"] == "portal") || sc.asks(&space, x, y).is_some();
            out["hand"] = json!(live);
            if space == "origin" {
                // an application's card on the home screen, for the bin an owner sees on it
                let mut card = J::Null;
                let mut at = id.clone();
                for _ in 0..8 {
                    let Some(n) = at.as_deref().and_then(|i| sc.node(&space, i)) else { break };
                    let i = at.clone().unwrap_or_default();
                    if n["in"] == "apps" && i.ends_with("_card") && sc.world.spaces.contains_key(i.trim_end_matches("_card")) && store.may("build").is_ok() {
                        if let Some(b) = sc.p.index.get(&i).and_then(|&e| sc.p.bounds(e)) {
                            let app = i.trim_end_matches("_card");
                            card = json!({"space": app, "name": name_of(&sc.world, app), "delete": store.may("manage").is_ok(), "box": [((b[0] - sc.region.x0) * sc.k).round(), ((b[1] - sc.region.y0) * sc.k).round(), ((b[2] - b[0]) * sc.k).round(), ((b[3] - b[1]) * sc.k).round()]});
                        }
                        break;
                    }
                    at = n["in"].as_str().map(str::to_string);
                }
                out["card"] = card;
            }
            if id != tab.hover {
                tab.hover = id;
                out["changed"] = json!(true);
            }
        }
        "scroll" => {
            let sc = scene(store, tab, fonts)?;
            let p = &sc.p;
            let (wx, wy) = (sc.region.x0 + x / sc.k, sc.region.y0 + y / sc.k);
            let mut g = match sc.at(x, y).and_then(|id| p.index.get(&id).copied()) {
                Some(e) if p.field(e, "scroll").is_some_and(medium_kernel::Value::truthy) => Some(e),
                Some(e) => p.scroller(e),
                None => None,
            };
            // over nothing, or in a list that cannot move: the page around the point
            if g.is_none() {
                g = p.scroller_at(wx, wy);
            }
            while let Some(at) = g {
                let room = (p.content_height(at) - p.geom(at).3).max(0.0);
                if room > 0.0 {
                    let now = p.offsets.get(&at).copied().unwrap_or(0.0);
                    let next = (now + o["dy"].as_f64().unwrap_or(0.0).clamp(-2000.0, 2000.0) / sc.k).clamp(0.0, room);
                    if (next - now).abs() > 0.01 {
                        tab.scrolls.insert(p.ids[at].clone(), next);
                        out["changed"] = json!(true);
                    }
                    break;
                }
                g = p.scroller(at);
            }
        }
        "cancel" => {
            out["changed"] = json!(tab.focus.take().is_some());
        }
        "type" => {
            let Some((id, target)) = tab.focus.take() else { return Ok(out) };
            let text: String = o["text"].as_str().unwrap_or("").chars().take(4000).collect();
            let (rev, world) = store.read()?;
            if world.space(&space)?.get(&id).is_some_and(medium_kernel::private_field){
                return Err(Reject::new("forbidden","Private inputs require the desktop app."))
            }
            let op = if target.is_empty() {
                json!({"op": "activate", "space": space, "id": id, "typed": text})
            } else {
                let number = world.space(&space)?.get(&target).is_some_and(|n| n["value"].is_number());
                let value = match text.trim().replace(',', "").parse::<f64>() {
                    Ok(v) if number && v.is_finite() => json!(v),
                    _ if number => {
                        out["said"] = json!("That field holds a number.");
                        out["changed"] = json!(true);
                        return Ok(out);
                    }
                    _ => json!(text),
                };
                json!({"op": "patch", "space": space, "id": target, "fields": {"value": value}, "hold": true})
            };
            store.commit(&json!({"base": rev, "author": HUMAN, "ops": [op]}))?;
            out["changed"] = json!(true);
        }
        "down" => {
            // what a finger or the mouse came down on that can be dragged: a slider's knob, a card on a board
            let sc = scene(store, tab, fonts)?;
            let mut at = sc.at(x, y);
            for _ in 0..8 {
                let Some(n) = at.as_ref().and_then(|i| sc.node(&space, i)) else { break };
                if n.get("drag").is_some() {
                    out["drag"] = json!(at);
                    break;
                }
                at = n["in"].as_str().map(str::to_string);
            }
            // a finger is wider than a knob, and a slider's filled part lies over its track: failing the
            // thing itself, the topmost draggable thing within a few points
            if out["drag"].is_null() {
                let (px, py, slop) = (sc.region.x0 + x / sc.k, sc.region.y0 + y / sc.k, 8.0 / sc.k);
                let near = (0..sc.p.ids.len()).rev().find(|&e| !sc.p.hidden(e) && sc.node(&space, &sc.p.ids[e]).is_some_and(|n| n.get("drag").is_some())
                    && sc.p.bounds(e).is_some_and(|b| px >= b[0] - slop && px <= b[2] + slop && py >= b[1] - slop && py <= b[3] + slop));
                if let Some(e) = near {
                    out["drag"] = json!(sc.p.ids[e]);
                }
            }
        }
        "drag" => {
            let sc = scene(store, tab, fonts)?;
            let id = o["id"].as_str().unwrap_or("");
            let Some(&e) = sc.p.index.get(id) else { return Ok(out) };
            let (s, ox, oy) = sc.p.placement(e);
            let (ex, ey, ..) = sc.p.geom(e);
            let (px, py) = (sc.region.x0 + x / sc.k, sc.region.y0 + y / sc.k);
            store.commit(&json!({"base": sc.rev, "author": HUMAN, "ops": [{"op": "activate", "space": space, "id": id, "pointer": [(px - ox) / s - ex, (py - oy) / s - ey]}]}))?;
            out["changed"] = json!(true);
        }
        "undo" => {
            store.may("build")?;
            // the last change someone made: the engine's own upkeep after it (the company's figures) is not what
            // the person means, and is made again by itself
            let rev = store.rev();
            let last = store.history(40)?.into_iter().find(|h| !matches!(h.1.as_str(), "data" | "engine")).map(|h| h.0);
            match last {
                Some(last) if last > 0 => {
                    store.commit(&json!({"base": rev, "author": HUMAN, "ops": [{"op": "restore", "revision": last - 1}]}))?;
                    let _ = store.refresh_company();
                    out["changed"] = json!(true);
                    out["said"] = json!("Undone.");
                }
                _ => out["said"] = json!("Nothing to undo."),
            }
        }
        "delete" => {
            store.may("manage")?;
            let app = o["space"].as_str().unwrap_or("");
            let (rev, world) = store.read()?;
            // only an application with a card among "Your apps": not the home screen, the company or the examples
            let card = format!("{app}_card");
            if !world.spaces.contains_key(app) || !world.space("origin").is_ok_and(|n| n.get(&card).is_some_and(|c| c["in"] == "apps")) {
                return Err(Reject::new("unknown_entity", "That application is not one that can be deleted here."));
            }
            store.commit(&json!({"base": rev, "author": HUMAN, "ops": [{"op": "delete", "space": "origin", "id": card, "tree": true}, {"op": "remove", "space": app}]}))?;
            out["changed"] = json!(true);
            out["said"] = json!("Deleted. Undo brings it back.");
        }
        "share" => {
            let app = o["space"].as_str().unwrap_or("");
            shareable(store, app)?;
            out["share"] = share_info(store, &store.read()?.1, app);
        }
        "publish" => {
            // a repository of the application's own, made with this machine's GitHub sign-in: an owner's to do
            store.may("manage")?;
            let app = o["space"].as_str().unwrap_or("").to_string();
            shareable(store, &app)?;
            let start = publishing().lock().map_err(|_| Reject::new("storage", "busy"))?.get(&app).is_none_or(|p| p.0.is_none());
            if start {
                if let Ok(mut p) = publishing().lock() {
                    p.insert(app.clone(), (Some(Instant::now()), String::new()));
                }
                let a = app.clone();
                std::thread::spawn(move || {
                    let said = match crate::publish(&json!({"space": a})).map(|t| serde_json::from_str::<J>(&t).unwrap_or(J::Null)) {
                        Ok(r) if r["updated"] == false => "Already up to date.".to_string(),
                        Ok(r) if r.get("updated").is_some() => "Updated on GitHub.".to_string(),
                        Ok(_) => "Published, private to you.".to_string(),
                        Err(e) => format!("{}{}", e.message, e.hint.as_deref().map(|h| format!(" · {h}")).unwrap_or_default()),
                    };
                    if let Ok(mut p) = publishing().lock() {
                        p.insert(a, (None, said));
                    }
                });
            }
            out["share"] = share_info(store, &store.read()?.1, &app);
        }
        "agent" => {
            store.may("build")?;
            match o["name"].as_str().filter(|a| medium_store::extra::installed_agents().iter().any(|i| i == a)) {
                Some(a) => medium_store::extra::choose_agent(a),
                None => medium_store::extra::forget_agent(),
            }
            out["changed"] = json!(true);
        }
        "skip" => {
            store.may("build")?;
            if let Some(id) = o["id"].as_i64() {
                store.close_suggestion(id, "dismissed");
            }
        }
        "suggest" => {
            store.may("build")?;
            let id = o["id"].as_i64().unwrap_or(-1);
            let shape = store.signals(true).into_iter().find(|c| c.id == id && c.verb == "suggest").and_then(|c| c.shape).ok_or_else(|| Reject::new("unknown_entity", "That suggestion is no longer open."))?;
            let own = o["text"].as_str().map(str::trim).filter(|t| !t.is_empty());
            // an answer in the person's own words carries what was suggested; a button stands for the request it was given
            let mut ask = match (own, o["opt"].as_u64().and_then(|i| shape["options"][i as usize]["ask"].as_str())) {
                (Some(t), _) => format!("{t}\n\n(The person wrote this in answer to your suggestion: \"{}\")", shape["text"].as_str().unwrap_or("")),
                (None, Some(a)) => a.to_string(),
                _ => return Err(Reject::new("malformed_request", "Choose an answer or write one.")),
            };
            let mut lines = vec![];
            for f in shape["fields"].as_array().into_iter().flatten() {
                let (name, label) = (f["name"].as_str().unwrap_or(""), f["label"].as_str().unwrap_or(""));
                let Some(value) = o["vals"][name].as_str().map(str::trim).filter(|v| !v.is_empty()) else { continue };
                if f["secret"] == true {
                    // a secret does not cross a network in the clear: it is typed at the machine, and kept there
                    if !local {
                        return Err(Reject::new("forbidden", format!("{label} is a secret. Type it in a browser on the machine that serves this world, so it does not cross the network.")));
                    }
                    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                        return Err(Reject::new("malformed_request", "that secret has no usable name"));
                    }
                    use std::os::unix::fs::PermissionsExt;
                    let dir = db_path().parent().unwrap_or(std::path::Path::new(".")).join("secrets");
                    let file = dir.join(name);
                    std::fs::create_dir_all(&dir).and_then(|_| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))).and_then(|_| std::fs::write(&file, value)).and_then(|_| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)))
                        .map_err(|e| Reject::new("storage", format!("Could not save {label}: {e}")))?;
                    lines.push(format!("- {label}: kept on this machine as the secret named {name}. You do not need its value and must not look for it: register the connector with --secret {name} and its program reads it at run time from the file \"$MEDIUM_SECRETS/{name}\". Never print it, and never put it in the world, in a message or in a log."));
                } else {
                    lines.push(format!("- {label}: {value}"));
                }
            }
            if !lines.is_empty() {
                ask = format!("{ask}\n\nThe person filled in:\n{}", lines.join("\n"));
            }
            let done = act(store, tab, &json!({"kind": "ask", "text": ask}), fonts, host, local)?;
            store.close_suggestion(id, "taken");
            return Ok(done);
        }
        "decide" => {
            // a proposal an agent made, accepted or rejected by someone who may change the applications
            store.may("build")?;
            let accept = o["accept"] == true;
            let id = o["id"].as_i64().ok_or_else(|| Reject::new("invalid_value", "Which proposal?"))?;
            store.decide(id, accept)?;
            let _ = store.refresh_company();
            out["changed"] = json!(true);
            out["said"] = json!(if accept { "Accepted." } else { "Rejected." });
        }
        "worker" => {
            store.may("manage")?;
            let (sp, worker, allowed) = (o["space"].as_str().unwrap_or(""), o["worker"].as_str().unwrap_or(""), o["allowed"] == true);
            let (_, world) = store.read()?;
            let wr = medium_store::work::workers(&world).into_iter().find(|w| w.space == sp && w.id == worker).ok_or_else(|| Reject::new("unknown_entity", "That worker is no longer waiting."))?;
            let c = medium_store::work::config(&world, &wr);
            // letting an agent build, or work in a folder, is decided at the machine it would run on
            if allowed && !local && matches!(c.mode.as_str(), "build" | "folder") {
                return Err(Reject::new("forbidden", "This worker would build or work on files. Allow it from a browser on the machine that serves this world."));
            }
            store.decide_worker(sp, worker, &c.harness, &c.mode, &c.target, allowed)?;
            use std::os::unix::process::CommandExt;
            let mut cmd = std::process::Command::new(medium_store::extra::home().join("medium"));
            cmd.arg("work").process_group(0).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            let _ = cmd.spawn();
            out["said"] = json!(if allowed { format!("{worker} may use {}. It starts now.", c.harness) } else { format!("{worker} will not run.") });
        }
        "stop" => {
            store.may("build")?;
            let mut slot = building().lock().map_err(|_| Reject::new("unavailable", "the builder is not answering"))?;
            if let Some(mut child) = slot.take() {
                if matches!(child.try_wait(), Ok(None)) {
                    // the whole crew: the request and every agent it started
                    let _ = std::process::Command::new("kill").args(["-TERM", &format!("-{}", child.id())]).status();
                    let _ = child.kill();
                    if let Some(k) = store.asks(10).ok().and_then(|a| a.into_iter().find(|k| k.status == "working")) {
                        let agent = k.agent.clone();
                        let _ = store.set_ask(k.id, "stopped", &agent);
                    }
                    out["said"] = json!("Stopped.");
                }
                let _ = child.wait();
            }
        }
        "composed" => {
            out["changed"] = json!(std::mem::take(&mut tab.composing));
        }
        "perf" => eprintln!("browser timing: {}", o["text"].as_str().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || " .,:=/".contains(*c)).take(300).collect::<String>()),
        "press" | "key" | "compose" => {
            let had = tab.focus.take().is_some();
            let sc = scene(store, tab, fonts)?;
            out["changed"] = json!(had);
            // a press outside an open menu closes it, as in the window: the state that shows it is put back
            let sc = if kind == "press" {
                let pt = (sc.region.x0 + x / sc.k, sc.region.y0 + y / sc.k);
                let p = &sc.p;
                let inside = |e: usize| p.bounds(e).is_some_and(|b| pt.0 >= b[0] && pt.0 <= b[2] && pt.1 >= b[1] && pt.1 <= b[3]);
                let nodes = sc.world.space(&space)?;
                let mut ops = vec![];
                for e in 0..p.ids.len() {
                    if !p.floats(e) || p.hidden(e) || inside(e) || p.text(e, "over").and_then(|a| p.index.get(&a).copied()).is_some_and(|a| inside(a)) {
                        continue;
                    }
                    if (0..p.ids.len()).any(|f| f != e && p.floats(f) && !p.hidden(f) && inside(f) && p.text(f, "over").and_then(|a| p.index.get(&a).copied()).and_then(|a| p.popover_of(a)) == Some(e)) {
                        continue;
                    }
                    let stored = nodes.get(&p.ids[e]).cloned().or_else(|| p.node(&p.ids[e]));
                    if let Some(J::Array(r)) = stored.as_ref().map(|n| &n["show"]) {
                        if let (3, Some("@"), Some(state), Some("value")) = (r.len(), r[0].as_str(), r.get(1).and_then(J::as_str), r.get(2).and_then(J::as_str)) {
                            let off = match nodes.get(state).map(|n| &n["value"]) { Some(J::String(_)) => json!(""), Some(J::Number(_)) => json!(0), _ => json!(false) };
                            ops.push(json!({"op": "patch", "space": space, "id": state, "fields": {"value": off}}));
                        }
                    }
                }
                if ops.is_empty() {
                    sc
                } else {
                    store.commit(&json!({"base": sc.rev, "author": HUMAN, "ops": ops}))?;
                    out["changed"] = json!(true);
                    scene(store, tab, fonts)?
                }
            } else {
                sc
            };
            if kind == "press" && space == "origin" && sc.at(x, y).is_some_and(|i| i == "ask_who" || i == "ask_who_i") && store.may("build").is_ok() {
                if let Some(b) = sc.p.index.get("ask_who").and_then(|&e| sc.p.bounds(e)) {
                    out["took"] = json!(true);
                    out["menu"] = json!([((b[0] - sc.region.x0) * sc.k).round(), ((b[1] - sc.region.y0) * sc.k).round(), ((b[2] - b[0]) * sc.k).round(), ((b[3] - b[1]) * sc.k).round()]);
                    return Ok(out);
                }
            }
            let words = if kind == "compose" { Some(String::new()) } else { sc.asks(&space, x, y).filter(|_| kind == "press") };
            if let Some(words) = words {
                // the request is typed where the window types it: on the home screen in its prompt, over
                // the card drawn there; anywhere else in a card of the browser's own
                let rect = |id: &str| sc.p.index.get(id).copied().filter(|&e| !sc.p.hidden(e)).and_then(|e| sc.p.bounds(e)).map(|b| json!([((b[0] - sc.region.x0) * sc.k).round(), ((b[1] - sc.region.y0) * sc.k).round(), ((b[2] - b[0]) * sc.k).round(), ((b[3] - b[1]) * sc.k).round()]));
                out["took"] = json!(true);
                out["ask"] = json!(words);
                if let Some(b) = rect("ask_card") {
                    out["box"] = b;
                    out["send"] = rect("ask_send").unwrap_or(J::Null);
                    out["k"] = json!(sc.k);
                    out["changed"] = json!(!tab.composing || had);
                    tab.composing = true;
                }
                return Ok(out);
            }
            let found = if kind == "key" {
                let name = o["key"].as_str().unwrap_or("").to_lowercase();
                let on = |k: &str| o[k] == true;
                (0..sc.p.ids.len()).filter(|&e| !sc.p.hidden(e)).find(|&e| sc.p.text(e, "keys").is_some_and(|k| medium_kernel::keys_match(&k, &name, on("cmd"), on("shift"), on("alt")))).map(|e| sc.p.ids[e].clone())
            } else {
                sc.pressed(&space, x, y)
            };
            out["took"] = json!(found.is_some());
            let Some(id) = found else { return Ok(out) };
            let Some(node) = sc.node(&space, &id) else { return Ok(out) };
            let e = sc.p.index.get(&id).copied();
            let editing = |target: String, value: String, out: &mut J| {
                let b = e.and_then(|e| sc.p.bounds(e)).unwrap_or([0.0; 4]);
                let px = |v: f64, o: f64| ((v - o) * sc.k).round();
                let ink = |n: &str, d: &str| { let c = medium_render::theme_in(&sc.world, &space, n, d); format!("rgb({},{},{})", c[0], c[1], c[2]) };
                out["edit"] = json!({"x": px(b[0], sc.region.x0), "y": px(b[1], sc.region.y0), "w": px(b[2], b[0]).max(40.0), "h": px(b[3], b[1]).max(16.0),
                    "size": (e.and_then(|e| sc.p.field(e, "size")).and_then(|v| v.num()).unwrap_or(13.0) * sc.k * 10.0).round() / 10.0,
                    "value": value, "many": node["lines"].as_f64().is_none_or(|l| l > 1.0) && px(b[3], b[1]) > 40.0, "ink": ink("ink", "#f5f4ef"), "bg": ink("surface", "#262624")});
                out["changed"] = json!(true);
                (id.clone(), target)
            };
            if medium_kernel::private_field(&node) {
                tab.focus=None;
                out["said"]=json!("Open the desktop app to use this private field.");
                return Ok(out)
            }
            if node["edit"].is_array() {
                tab.focus = Some(editing(String::new(), String::new(), &mut out));
            } else if let Some(target) = node["edit"].as_str() {
                let now = sc.p.get(target, "value").map(|v| v.text()).unwrap_or_default();
                tab.focus = Some(editing(target.to_string(), now, &mut out));
            } else if node["kind"] == "portal" {
                let to = node["space"].as_str().unwrap_or("").to_string();
                if sc.world.spaces.contains_key(&to) {
                    *tab = Tab { space: to, size: tab.size, files: std::mem::take(&mut tab.files), ..Default::default() };
                    out["changed"] = json!(true);
                }
            } else if let Some(a) = node.get("action") {
                let said = a.to_string();
                if a[0] == "go" {
                    let to = e.and_then(|e| sc.p.destination(&sc.p.action(e).filter(|x| x[0] == "go").unwrap_or_else(|| a.clone())[1], &sc.world.library)).filter(|s| sc.world.spaces.contains_key(s));
                    if let Some(to) = to {
                        *tab = Tab { space: to, size: tab.size, files: std::mem::take(&mut tab.files), ..Default::default() };
                        out["changed"] = json!(true);
                    }
                } else if a[0] == "choose" {
                    out["said"] = json!("Choosing a file works in the window on the machine itself.");
                } else if said.contains("\"company_seat\"") {
                    // a seat in a browser comes from its link, and the machine's own seat is not a browser's to move
                    out["said"] = json!(match store.seat() { Some((m, _)) => format!("In this browser you sit as {m}."), None => "Nobody is seated yet.".to_string() });
                } else if said.contains("\"company_invite\"") {
                    // a member's link, given to the owner who pressed and to nobody else: it is not written
                    // into the world, where every member would read it
                    store.may("manage")?;
                    let row = id.rsplit_once('.').and_then(|(_, n)| n.parse::<usize>().ok());
                    let people = sc.world.space(&space)?.values().find(|n| n["source"] == "company_people").map(|n| n["value"].clone()).unwrap_or_default();
                    let who = row.and_then(|i| people.get(i + 1)).map(|m| (m[1].as_str().unwrap_or("").to_string(), m[2].as_str().unwrap_or("").to_string()));
                    if let Some((member, name)) = who {
                        let token = store.invite(&member, false)?;
                        out["copy"] = json!(match public_url() { Some(u) => format!("{u}/join/{token}"), None => format!("http://{host}/join/{token}") });
                        out["said"] = json!(format!("Link for {name} copied. Whoever opens it sits here as {name}."));
                    }
                } else {
                    if ["\"company_new_member\"", "\"company_set_role\"", "\"company_remove\""].iter().any(|k| said.contains(k)) {
                        store.may("manage")?;
                    }
                    store.commit(&json!({"base": sc.rev, "author": HUMAN, "ops": [{"op": "activate", "space": space, "id": id}]}))?;
                    out["changed"] = json!(true);
                    if said.contains("\"company_") {
                        let _ = store.refresh_company();
                    }
                }
            }
        }
        "ask" => {
            let text = o["text"].as_str().unwrap_or("").trim().to_string();
            if text.is_empty() {
                return Ok(out);
            }
            store.may("build")?;
            let mut slot = building().lock().map_err(|_| Reject::new("unavailable", "the builder is not answering"))?;
            if slot.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
                return Err(Reject::new("busy", "Something is being built already. One at a time, so the machine stays quick for everyone."));
            }
            let Some(agent) = medium_store::extra::which_agent() else { return Err(Reject::new("unavailable", "No agent is installed on the machine that serves this world.")) };
            use std::os::unix::process::CommandExt;
            let mut cmd = std::process::Command::new(medium_store::extra::home().join("medium"));
            cmd.args(["ask", "--space", &space]);
            for f in std::mem::take(&mut tab.files) {
                cmd.arg("--file").arg(f);
            }
            cmd.arg(&text).env("MEDIUM_AGENT", &agent).env("MEDIUM_OWNER", std::process::id().to_string()).process_group(0).stdin(std::process::Stdio::null());
            match store.seat() {
                Some((m, _)) => cmd.env("MEDIUM_SEAT", m),
                None => cmd.env_remove("MEDIUM_SEAT"),
            };
            let log = db_path().parent().unwrap_or(std::path::Path::new(".")).join("ask-web.log");
            match std::fs::File::create(&log).and_then(|f| Ok((f.try_clone()?, f))) {
                Ok((a, b)) => { cmd.stdout(a).stderr(b); }
                Err(_) => { cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()); }
            }
            *slot = Some(cmd.spawn().map_err(|e| Reject::new("unavailable", format!("could not start: {e}")))?);
            store.note_activity(&space, "starting");
            out["said"] = json!("Started. It appears here as it is built.");
        }
        _ => return Err(Reject::new("malformed_request", "unknown kind")),
    }
    Ok(out)
}

/// Who a request is from: the member its link belongs to. Ok(None) is a world with no members yet, open to
/// this machine only. Err is a browser with no link.
fn member(store: &medium_store::Store, r: &Request) -> Result<Option<String>, ()> {
    if store.members().is_empty() {
        return Ok(None);
    }
    r.cookie.as_deref().and_then(|t| store.invited(t)).map(Some).ok_or(())
}

fn handle(mut s: TcpStream) {
    let Some(r) = read_request(&mut s) else { return respond(&mut s, "400 Bad Request", "text/plain", "", b"bad request") };
    let Ok(mut store) = open() else { return respond(&mut s, "500 Internal Server Error", "text/plain", "", b"the world could not be opened") };
    if let Some(token) = r.path.strip_prefix("/join/") {
        return match store.invited(token) {
            Some(_) => respond(&mut s, "303 See Other", "text/plain", &format!("Set-Cookie: medium={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000\r\nLocation: /\r\n"), b""),
            None => respond(&mut s, "403 Forbidden", "text/html; charset=utf-8", "", NO_LINK.as_bytes()),
        };
    }
    let who = match member(&store, &r) {
        Ok(w) => w,
        Err(()) => return respond(&mut s, "403 Forbidden", "text/html; charset=utf-8", "", NO_LINK.as_bytes()),
    };
    store.act_as(who.as_deref());
    let key = format!("{}|{}", r.cookie.clone().unwrap_or_default(), r.query.get("t").map(String::as_str).unwrap_or(""));
    let tab_of = |key: &str| tabs().lock().ok().and_then(|t| t.get(key).cloned()).unwrap_or_else(|| Tab { space: "origin".into(), size: (1280.0, 800.0), ..Default::default() });
    let keep = |key: String, mut tab: Tab| {
        tab.seen = Some(Instant::now());
        if let Ok(mut t) = tabs().lock() {
            t.retain(|_, v| v.seen.is_some_and(|s| s.elapsed() < Duration::from_secs(3600)));
            if t.len() < 2000 || t.contains_key(&key) {
                t.insert(key, tab);
            }
        }
    };
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") => respond(&mut s, "200 OK", "text/html; charset=utf-8", "Content-Security-Policy: default-src 'self'; img-src 'self' blob:; style-src 'unsafe-inline'; script-src 'unsafe-inline'\r\n", page().as_bytes()),
        ("GET", p) if p.starts_with("/font/") => match FONTS.iter().find(|f| p == format!("/font/{}", f.0)) {
            Some((_, bytes)) => respond(&mut s, "200 OK", "font/woff2", "Cache-Control: public, max-age=31536000, immutable\r\n", bytes),
            None => respond(&mut s, "404 Not Found", "text/plain", "", b"not found"),
        },
        ("GET", "/frame") => {
            let mut tab = tab_of(&key);
            let num = |k: &str, d: f64| r.query.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(d);
            tab.size = (num("w", 1280.0), num("h", 800.0));
            let light = r.query.get("l").is_some_and(|v| v == "1");
            if light != tab.light {
                // the other theme: what the tab was simulating was in the colours it had
                tab.light = light;
                tab.sim = None;
            }
            let fonts = Fonts::system();
            match scene_at(&store, &mut tab, &fonts, true) {
                Ok(sc) => {
                    let live = if tab.sim.is_some() { 2 } else if sc.p.uses_time { 1 } else { 0 };
                    let width = (sc.region.width() * sc.k * num("d", 1.0).clamp(1.0, 2.0)).round().clamp(64.0, 2600.0) as u16;
                    let png = medium_render::cpu::png_with(&sc.cmds, sc.region, width, medium_render::theme_in(&sc.world, &tab.space, "bg", "#06141b"), &pictures(&store).unwrap_or_default());
                    let extra = format!("X-Rev: {}\r\nX-Space: {}\r\nX-Live: {live}\r\n", sc.rev, tab.space);
                    keep(key, tab);
                    respond(&mut s, "200 OK", "image/png", &extra, &png)
                }
                Err(e) => respond(&mut s, "500 Internal Server Error", "text/plain; charset=utf-8", "", e.message.as_bytes()),
            }
        }
        ("GET", "/wait") => {
            // the company's own data is kept current here too, for when no window is open on the machine
            store.here_now(&tab_of(&key).space);
            let _ = store.refresh_company();
            let seen = r.query.get("r").and_then(|v| v.parse::<i64>().ok()).unwrap_or(-1);
            let began = Instant::now();
            let mut rev = store.rev();
            // what stands over the world (suggestions, workers asking, a build under way) changes without a revision
            let running = || building().lock().ok().is_some_and(|mut b| b.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))));
            let (side, was) = (store.data_version(), r.query.get("b").map(String::as_str) == Some("1"));
            while rev == seen && store.data_version() == side && (running() == was || !r.query.contains_key("b")) && began.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(350));
                rev = store.rev();
            }
            let tab = tab_of(&key);
            let world = store.read().map(|w| w.1);
            let busy = building().lock().ok().is_some_and(|mut b| b.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))));
            // what the agents are doing, in their own plain words: not the engine's bookkeeping
            let note = store.activity(8).into_iter().rev().find(|a| a.1 < 45.0 && matches!(a.3.as_str(), "intent" | "says" | "suggest") && !matches!(a.2.as_str(), "engine" | "data" | HUMAN) && !a.5.starts_with('{'))
                .map(|a| format!("{} · {}", a.2, a.5.chars().take(90).collect::<String>())).unwrap_or_default();
            let members = store.members();
            let mine = members.iter().find(|m| Some(&m.id) == who.as_ref());
            let others = store.online().into_iter().filter(|o| Some(&o.0) != who.as_ref()).count();
            let me = mine.map(|m| format!("{} · {}{}", m.name, m.role, match others { 0 => String::new(), 1 => " · 1 other here".into(), n => format!(" · {n} others here") })).unwrap_or_default();
            let (name, role) = mine.map(|m| (m.name.clone(), m.role.clone())).unwrap_or_default();
            respond_json(&mut s, json!({"rev": rev, "space": tab.space, "title": world.as_ref().map(|w| name_of(w, &tab.space)).unwrap_or_default(), "busy": busy, "name": name, "role": role, "note": note, "me": me, "ui": overlay(&store, &tab.space)}))
        }
        ("POST", "/file") => {
            // a file for the next request: kept beside the world, under a name of the server's own making
            if let Err(e) = store.may("build") {
                return respond_json(&mut s, json!({"said": e.message}));
            }
            let name: String = r.query.get("name").map(String::as_str).unwrap_or("file").chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).take(80).collect();
            let name = name.trim_start_matches('.').to_string();
            let mut tab = tab_of(&key);
            if r.body.is_empty() || name.is_empty() || tab.files.len() >= 4 {
                return respond_json(&mut s, json!({"said": "That file could not be attached (up to four, 8 MB each)."}));
            }
            let dir = db_path().parent().unwrap_or(std::path::Path::new(".")).join("uploads");
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
            let path = dir.join(format!("{stamp}-{name}"));
            match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &r.body)) {
                Ok(()) => {
                    tab.files.push(std::fs::canonicalize(&path).unwrap_or(path));
                    let n = tab.files.len();
                    keep(key, tab);
                    respond_json(&mut s, json!({"said": format!("{name} attached{}. Say what to build from it.", if n > 1 { format!(" ({n} files)") } else { String::new() })}))
                }
                Err(e) => respond_json(&mut s, json!({"said": format!("Could not keep the file: {e}")})),
            }
        }
        ("GET", "/share") => {
            let app = r.query.get("space").map(String::as_str).unwrap_or("");
            if let Err(e) = shareable(&store, app) {
                return respond(&mut s, "403 Forbidden", "text/plain; charset=utf-8", "", e.message.as_bytes());
            }
            let file = |ext: &str| format!("Content-Disposition: attachment; filename=\"{}.{ext}\"\r\n", app.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-', "_"));
            if r.query.get("what").map(String::as_str) == Some("picture") {
                // as the window's own picture of it: the app at 1280 × 800, drawn 1600 wide
                let mut tab = Tab { space: app.to_string(), size: (1280.0, 800.0), light: r.query.get("l").is_some_and(|v| v == "1"), ..Default::default() };
                let fonts = Fonts::system();
                match scene_at(&store, &mut tab, &fonts, false) {
                    Ok(sc) => {
                        let png = medium_render::cpu::png_with(&sc.cmds, sc.region, 1600, medium_render::theme_in(&sc.world, app, "bg", "#06141b"), &pictures(&store).unwrap_or_default());
                        respond(&mut s, "200 OK", "image/png", &file("png"), &png)
                    }
                    Err(e) => respond(&mut s, "500 Internal Server Error", "text/plain; charset=utf-8", "", e.message.as_bytes()),
                }
            } else {
                match store.app_file(app) {
                    Ok(doc) => respond(&mut s, "200 OK", "application/json", &file("medium.json"), serde_json::to_string_pretty(&doc).unwrap_or_default().as_bytes()),
                    Err(e) => respond(&mut s, "500 Internal Server Error", "text/plain; charset=utf-8", "", e.message.as_bytes()),
                }
            }
        }
        ("POST", "/do") => {
            let Ok(o) = serde_json::from_slice::<J>(&r.body) else { return respond(&mut s, "400 Bad Request", "text/plain", "", b"bad request") };
            let key = format!("{}|{}", r.cookie.clone().unwrap_or_default(), o["t"].as_str().unwrap_or(""));
            let mut tab = tab_of(&key);
            let fonts = Fonts::system();
            let before = (store.rev(), tab.space.clone());
            let out = match act(&mut store, &mut tab, &o, &fonts, &r.host, r.local) {
                Ok(v) => v,
                Err(e) => json!({"changed": true, "said": e.message}),
            };
            let mut out = out;
            // what the person did starts simulated time again from the world as it now is, as in the window
            if out["changed"] == true && !matches!(o["kind"].as_str(), Some("hover" | "scroll")) || before != (store.rev(), tab.space.clone()) {
                tab.sim = None;
            }
            out["space"] = json!(tab.space);
            out["title"] = json!(store.read().map(|w| name_of(&w.1, &tab.space)).unwrap_or_default());
            keep(key, tab);
            respond_json(&mut s, out)
        }
        _ => respond(&mut s, "404 Not Found", "text/plain", "", b"not found"),
    }
}

/// `medium serve [--port N] [--lan]`: serves the world to browsers until stopped.
pub fn serve(args: &[String]) -> Result<String, Reject> {
    serve_and(args, false)
}

/// `medium start [NAME] [--port N] [--lan]`: the one command. Makes NAME the first member when the world
/// has none, serves the world, and opens it in this machine's browser, seated.
pub fn start(args: &[String]) -> Result<String, Reject> {
    let name = args.first().filter(|a| !a.starts_with("--"));
    let mut store = open()?;
    if let (Some(name), true) = (name, store.members().is_empty()) {
        let m = store.add_member(name, None)?;
        eprintln!("{} is the first member here, and its owner.", m.name);
    }
    drop(store);
    let _ = crate::ensure_company();
    serve_and(&args[name.is_some() as usize..], true)
}

fn serve_and(args: &[String], browser: bool) -> Result<String, Reject> {
    let (mut port, mut lan, mut i) = (7878u16, false, 0);
    while i < args.len() {
        match args[i].as_str() {
            "--lan" => lan = true,
            "--port" => {
                i += 1;
                port = args.get(i).and_then(|p| p.parse().ok()).ok_or_else(|| usage("--port needs a number"))?;
            }
            _ => return Err(usage("serve [--port N] [--lan]")),
        }
        i += 1;
    }
    let mut store = open()?;
    if let Some(seed) = std::env::var_os("MEDIUM_SEED").and_then(|p| std::fs::read_to_string(p).ok()) {
        store.adopt_home(&seed)?;
    }
    let members = store.members();
    if lan && members.is_empty() {
        return Err(Reject::new("not_allowed", "a world with no members is open to anyone who reaches it, so it is served to this machine only").hint("add yourself first: medium member add \"Your name\", then serve --lan"));
    }
    let listener = TcpListener::bind((if lan { "0.0.0.0" } else { "127.0.0.1" }, port)).map_err(|e| Reject::new("unavailable", format!("port {port} cannot be used: {e}")).hint("another serve may be running; try --port with another number"))?;
    let _ = STARTED.set(Instant::now());
    let host = if lan { lan_address().unwrap_or_else(|| "THIS-MACHINE".into()) } else { "localhost".into() };
    eprintln!("Serving this world at http://{host}:{port}/{}", if lan { "  (to this network)" } else { "  (to this machine only; --lan opens it to the network)" });
    let mut first = format!("http://localhost:{port}/");
    if members.is_empty() {
        eprintln!("No members yet: anyone on this machine may use it. `medium start \"Your name\"` starts the organisation.");
    } else {
        eprintln!("Each person comes in by their own link: an owner copies it from the Company screen, or `medium invite ID` prints it.");
        if let Some(t) = store.seat().filter(|s| s.1 == "owner").and_then(|s| { let mut st = open().ok()?; st.invite(&s.0, false).ok() }) {
            match public_url() {
                Some(u) => eprintln!("Yours: {u}/join/{t}"),
                None => eprintln!("Yours: http://{host}:{port}/join/{t}"),
            }
            first = format!("http://localhost:{port}/join/{t}");
        }
    }
    if browser && std::env::var_os("MEDIUM_NO_OPEN").is_none() {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            let _ = std::process::Command::new("open").arg(&first).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        });
    }
    eprintln!("Ctrl-C stops it.");
    drop(store);
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if OPEN.load(Ordering::Relaxed) >= MOST {
            respond(&mut stream, "503 Service Unavailable", "text/plain", "Retry-After: 2\r\n", b"busy");
            continue;
        }
        OPEN.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            handle(stream);
            OPEN.fetch_sub(1, Ordering::Relaxed);
        });
    }
    Ok(json!({"served": true}).to_string())
}

/// The address people reach this world at when it runs on a host, behind that host's own HTTPS: what
/// `MEDIUM_PUBLIC_URL` says (`https://my-app.example.com`). Members' links are written with it.
pub fn public_url() -> Option<String> {
    let u = std::env::var("MEDIUM_PUBLIC_URL").ok()?;
    let u = u.trim().trim_end_matches('/');
    (u.starts_with("https://") || u.starts_with("http://")).then(|| u.to_string())
}

/// This machine's address on the local network, found without sending anything.
pub fn lan_address() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    s.local_addr().ok().map(|a| a.ip().to_string()).filter(|a| a != "0.0.0.0")
}

/// The page, with the engine's icons it uses written into it: the same Lineicons the screens are drawn with.
fn page() -> String {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| {
        let used = [("trash", "trash-2"), ("share", "share-2"), ("link", "link"), ("file", "download"), ("picture", "image"), ("sun", "sun"), ("moon", "moon")];
        let icons: serde_json::Map<String, J> = used.iter().filter_map(|(key, name)| {
            let (style, data) = (medium_kernel::icons::style(name)?, medium_kernel::icons::get(name)?);
            let paths: Vec<J> = data.split('|').map(|d| match d.strip_prefix('!') { Some(d) => json!([1, d]), None => json!([0, d]) }).collect();
            let grid = style.strip_prefix('f').map(|g| g.trim_end_matches('h').replace('x', " "));
            Some((key.to_string(), match grid {
                Some(g) => json!({"v": format!("0 0 {g}"), "flip": style.ends_with('h'), "d": paths}),
                None => json!({"s": true, "d": paths}),
            }))
        }).collect();
        PAGE.replace("/*ICONS*/{}", &J::Object(icons).to_string())
    }).clone()
}

const NO_LINK: &str = r#"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Medium</title>
<body style="margin:0;height:100vh;display:grid;place-items:center;background:#06141b;color:#a3afb5;font:15px/1.6 'Helvetica Neue',Arial,sans-serif">
<div style="max-width:360px;padding:24px;text-align:center"><div style="font:400 34px/1.1 Newsreader,'Iowan Old Style',Georgia,serif;letter-spacing:-.015em;color:#e6e9ea;margin-bottom:14px">This world is by invitation.</div>
Ask an owner for your link. It seats you here as yourself, so what you build and do is on record as yours.</div></body>"#;

const PAGE: &str = r##"<!doctype html><html><head><meta charset="utf-8">
<meta name="theme-color" content="#06141b">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no">
<title>Medium</title>
<style>
@font-face{font-family:"Instrument Sans";src:url(/font/InstrumentSans-400.woff2) format("woff2");font-weight:400;font-display:swap}
@font-face{font-family:"Instrument Sans";src:url(/font/InstrumentSans-500.woff2) format("woff2");font-weight:500;font-display:swap}
@font-face{font-family:"Instrument Sans";src:url(/font/InstrumentSans-600.woff2) format("woff2");font-weight:600;font-display:swap}
@font-face{font-family:"Newsreader";src:url(/font/Newsreader-300.woff2) format("woff2");font-weight:300;font-display:swap}
@font-face{font-family:"Newsreader";src:url(/font/Newsreader-400.woff2) format("woff2");font-weight:400;font-display:swap}
@font-face{font-family:"Newsreader";src:url(/font/Newsreader-400-Italic.woff2) format("woff2");font-weight:400;font-style:italic;font-display:swap}
@font-face{font-family:"Newsreader";src:url(/font/Newsreader-500.woff2) format("woff2");font-weight:500;font-display:swap}
/* Meridian, tuned to Tribe's tokens: Night by default, Paper in the light theme. Colour is ink on a ground; strong colour appears only as light. */
:root{--bg:#06141b;--raised:#0b1c24;--raised2:#11252e;--ink:#fafaf8;--muted:#a3afb5;--faint:#475760;--line:#1b2f39;--strong:#5d6d75;
  --action:#fafaf8;--on-action:#06141b;--signal:#ff7c0f;--glow-a:#65d9ee;--glow-b:#0a99c3;--focus:#65d9ee;--danger:#f2846f;
  --glass:rgba(11,28,36,.78);--veil:rgba(6,20,27,.62);--hover:rgba(250,250,248,.06);
  --serif:"Newsreader","Iowan Old Style",Georgia,serif;--sans:"Instrument Sans","Helvetica Neue",Arial,sans-serif;
  --ease:cubic-bezier(.22,.7,.24,1);--quick:200ms;--slow:420ms;color-scheme:dark}
:root[data-theme=light]{--bg:#fafaf8;--raised:#f4f4f2;--raised2:#ebebe2;--ink:#06141b;--muted:#4f5b61;--faint:#a9a197;--line:#e2e1d9;--strong:#8a8276;
  --action:#06141b;--on-action:#fafaf8;--signal:#d9620a;--focus:#0a87ad;--danger:#b93a26;
  --glass:rgba(244,244,242,.84);--veil:rgba(250,250,248,.62);--hover:rgba(6,20,27,.05);color-scheme:light}
html,body{margin:0;height:100%;background:var(--bg);overflow:hidden;font:13.5px/1.35 var(--sans);color:var(--muted);-webkit-text-size-adjust:100%;-webkit-font-smoothing:antialiased;transition:background-color var(--slow) var(--ease),color var(--slow) var(--ease)}
#stage{position:absolute;inset:0;overflow:hidden;touch-action:none}
#stage.wide{overflow-x:auto;touch-action:pan-x;scrollbar-width:none}#stage.wide::-webkit-scrollbar{display:none}
#v,#was{position:absolute;left:0;top:0;display:block;user-select:none;-webkit-user-select:none}
#was{pointer-events:none;opacity:0;transition:opacity 360ms var(--ease)}#was.on{opacity:1;transition:none}
#pick{display:none}
button,input,textarea{font-family:inherit}
:focus-visible{outline:2px solid var(--focus);outline-offset:3px}
.pill{position:fixed;bottom:14px;display:flex;align-items:center;gap:14px;height:34px;padding:0 16px;border-radius:999px;background:var(--glass);border:1px solid var(--line);-webkit-backdrop-filter:blur(18px) saturate(1.2);backdrop-filter:blur(18px) saturate(1.2);white-space:nowrap;font-size:11.5px;font-weight:500;letter-spacing:.1em;text-transform:uppercase;transition:background-color var(--slow) var(--ease),border-color var(--slow) var(--ease),opacity var(--quick) var(--ease)}
#status{left:14px;max-width:62vw}#status:empty{display:none}
#status>span{transition:color var(--quick) var(--ease)}
#home,#chg,#undo,#share,#theme{cursor:pointer;color:var(--muted)}#home:hover,#chg:hover,#undo:hover,#share:hover,#theme:hover{color:var(--ink)}
#theme{display:flex;align-items:center}#theme svg{width:17px;height:17px}
#chg{right:14px}#chg kbd{font:inherit;color:var(--faint);margin-left:8px}
#note{overflow:hidden;text-overflow:ellipsis;color:var(--muted);text-transform:none;letter-spacing:0;font-weight:400;font-size:12.5px;animation:rise var(--slow) var(--ease)}
#dot{width:7px;height:7px;border-radius:50%;background:var(--signal);box-shadow:0 0 10px 2px color-mix(in srgb,var(--signal) 55%,transparent);animation:breathe 2.4s ease-in-out infinite}
@keyframes breathe{50%{opacity:.35;box-shadow:0 0 4px 0 color-mix(in srgb,var(--signal) 30%,transparent)}}
#ed{position:absolute;box-sizing:border-box;border:0;outline:1px solid var(--focus);border-radius:4px;margin:0;padding:0 2px;font-family:inherit;resize:none}
textarea.say{box-sizing:border-box;border:0;outline:0;margin:0;padding:0;resize:none;background:transparent;color:var(--ink);font-family:inherit;line-height:1.35;caret-color:var(--signal)}
textarea.say::placeholder{color:var(--faint)}
textarea.home{position:absolute}
#composer{position:fixed;left:50%;bottom:22px;transform:translateX(-50%);width:min(680px,calc(100vw - 28px));box-sizing:border-box;background:var(--glass);border:1px solid var(--line);border-radius:6px;-webkit-backdrop-filter:blur(22px) saturate(1.2);backdrop-filter:blur(22px) saturate(1.2);padding:18px 22px 12px;animation:lift var(--slow) var(--ease)}
#composer textarea{width:100%;height:46px;font-size:16px}
#composer .row{display:flex;align-items:center;gap:10px;color:var(--muted);margin-top:6px}
#composer .plus,#composer .go{width:32px;height:32px;border-radius:4px;display:flex;align-items:center;justify-content:center;cursor:pointer;border:1px solid var(--line);color:var(--ink);font-size:17px;transition:background-color var(--quick) var(--ease),color var(--quick) var(--ease),border-color var(--quick) var(--ease)}
#composer .plus:hover{background:var(--hover)}
#composer .go.on{background:var(--action);border-color:var(--action);color:var(--on-action)}#composer .who{margin-left:auto;cursor:pointer;transition:color var(--quick) var(--ease)}#composer .who:hover{color:var(--ink)}
#stop{cursor:pointer;color:var(--signal)}
#cardb{position:absolute;display:flex;gap:6px;animation:rise var(--quick) var(--ease)}#cardb div{width:28px;height:28px;border-radius:4px;background:var(--glass);border:1px solid var(--line);-webkit-backdrop-filter:blur(10px);backdrop-filter:blur(10px);display:flex;align-items:center;justify-content:center;cursor:pointer;color:var(--ink);transition:background-color var(--quick) var(--ease),color var(--quick) var(--ease)}
#cardb div:hover{background:var(--raised2)}#cardb .del:hover{color:var(--danger)}#cardb svg{width:16px;height:16px}#veil .ic svg{width:18px;height:18px}
#veil{position:fixed;inset:0;background:var(--veil);-webkit-backdrop-filter:blur(6px);backdrop-filter:blur(6px);display:flex;align-items:center;justify-content:center;z-index:6;animation:fade var(--quick) var(--ease)}
#veil .card{width:min(380px,calc(100vw - 40px));box-sizing:border-box;padding:22px 22px 20px;animation:lift var(--slow) var(--ease)}
#veil .t{font:400 22px/1.2 var(--serif);letter-spacing:-.01em;color:var(--ink)}#veil .s{color:var(--muted);margin-top:8px;line-height:1.5}
#veil .rows{display:flex;flex-direction:column;margin-top:16px;border-top:1px solid var(--line)}
#veil .row{display:flex;align-items:center;gap:14px;padding:12px 4px;border-bottom:1px solid var(--line);cursor:pointer;text-decoration:none;color:var(--ink);transition:background-color var(--quick) var(--ease),padding var(--quick) var(--ease)}
#veil .row:hover{background:var(--hover);padding-left:10px}#veil .row.off{cursor:default;opacity:.55}#veil .row.off:hover{background:none;padding-left:4px}#veil .row.red{color:var(--danger)}
#veil .ic{width:20px;display:flex;justify-content:center}#veil .n{font-size:13.5px;font-weight:500}#veil .a{font-size:12px;color:var(--muted);margin-top:2px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:280px}
#veil .top{display:flex;align-items:flex-start}#veil .top .x{margin-left:auto;cursor:pointer;color:var(--muted);font-size:20px;line-height:16px;transition:color var(--quick) var(--ease)}#veil .top .x:hover{color:var(--ink)}
#veil .foot{display:block;font-size:12px;letter-spacing:0;text-transform:none;color:var(--muted);margin-top:14px;line-height:1.45}#veil .foot.said{color:var(--signal)}
.chip{position:static;align-self:flex-end;cursor:pointer;color:var(--ink)}.card .x{float:right;font-size:18px;line-height:14px;color:var(--muted);cursor:pointer}
#side{position:fixed;right:14px;bottom:60px;width:min(340px,calc(100vw - 28px));display:flex;flex-direction:column;gap:10px}
#side>*{animation:rise var(--slow) var(--ease) both}
.card{background:var(--raised);border:1px solid var(--line);border-radius:6px;padding:16px 18px;color:var(--ink);transition:background-color var(--slow) var(--ease),border-color var(--slow) var(--ease)}
#side .card{background:var(--glass);-webkit-backdrop-filter:blur(18px) saturate(1.2);backdrop-filter:blur(18px) saturate(1.2)}
.card .by{color:var(--muted);font-size:11px;font-weight:500;letter-spacing:.14em;text-transform:uppercase;margin-bottom:8px}
.card .t{font:400 17px/1.35 var(--serif);letter-spacing:-.005em}
.card ol{margin:10px 0 0;padding-left:18px;color:var(--muted);line-height:1.5}
.card .opts{display:flex;flex-wrap:wrap;gap:8px;margin-top:14px}
.b{font:500 11.5px/1 var(--sans);letter-spacing:.12em;text-transform:uppercase;border:1px solid var(--strong);border-radius:4px;padding:9px 14px;background:transparent;color:var(--ink);cursor:pointer;text-align:left;transition:background-color var(--quick) var(--ease),color var(--quick) var(--ease),border-color var(--quick) var(--ease)}
.b:hover{background:var(--action);border-color:var(--action);color:var(--on-action)}
.b.on{background:var(--action);border-color:var(--action);color:var(--on-action)}.b.on:hover{background:transparent;color:var(--ink);border-color:var(--strong)}
.b.red{background:var(--danger);border-color:var(--danger);color:var(--on-action)}.b.red:hover{background:transparent;color:var(--danger)}
.card .f{width:100%;box-sizing:border-box;margin-top:10px;height:34px;border-radius:4px;border:1px solid var(--strong);background:transparent;color:var(--ink);padding:0 10px;font:inherit;outline:none;transition:border-color var(--quick) var(--ease)}
.card .f::placeholder{color:var(--muted)}.card .f:focus{border-color:var(--focus)}
.card .foot{display:flex;justify-content:space-between;margin-top:12px;color:var(--muted);font-size:11.5px;letter-spacing:.1em;text-transform:uppercase}.lk{cursor:pointer;transition:color var(--quick) var(--ease)}.lk:hover{color:var(--ink)}
#menu{position:fixed;width:270px;box-sizing:border-box;background:var(--glass);border:1px solid var(--line);border-radius:6px;-webkit-backdrop-filter:blur(22px) saturate(1.2);backdrop-filter:blur(22px) saturate(1.2);padding:6px;z-index:5;animation:lift var(--quick) var(--ease)}
#menu .r{padding:9px 10px;border-radius:4px;cursor:pointer;transition:background-color var(--quick) var(--ease)}#menu .r:hover{background:var(--hover)}#menu .r.on .l::after{content:'  ✓';color:var(--signal)}
#menu .r.off{opacity:.45;cursor:default}#menu .l{color:var(--ink);font-weight:500}#menu .a{color:var(--muted);font-size:12px;margin-top:1px}
@keyframes rise{from{opacity:0;transform:translateY(6px)}to{opacity:1;transform:none}}
@keyframes lift{from{opacity:0;transform:translateY(8px) scale(.985)}to{opacity:1;transform:none}}
@keyframes fade{from{opacity:0}to{opacity:1}}
#composer{animation-name:lift2}@keyframes lift2{from{opacity:0;transform:translate(-50%,8px)}to{opacity:1;transform:translate(-50%,0)}}
@media (prefers-reduced-motion:reduce){*,*::before,*::after{animation-duration:1ms!important;animation-iteration-count:1!important;transition-duration:1ms!important}}
</style></head><body>
<div id="stage"><canvas id="v"></canvas><canvas id="was"></canvas></div>
<div id="side"></div><div id="status" class="pill"></div><div id="chg" class="pill" style="display:none">Change this app<kbd>/</kbd></div><input id="pick" type="file">
<script>
const tab=Math.random().toString(36).slice(2),stage=document.getElementById('stage'),img=document.getElementById('v'),ctx=img.getContext('2d'),$=i=>document.getElementById(i);
let rev=-1,drawing=false,again=false,ed=null,said=0,queue=Promise.resolve(),liveT=0,space='origin',me={},note='',busy=false,cp=null,draft='',ui={},uiKey='',sugI=0,sugOpen=false;
const el=(tag,cls,text)=>{const e=document.createElement(tag);if(cls)e.className=cls;if(text!=null)e.textContent=text;return e};
document.addEventListener('visibilitychange',()=>{if(!document.hidden)draw()});
// a screen is laid out for 900 points across; a narrower browser shows it at a size that can be read and pans sideways
const size=()=>{const cw=stage.clientWidth,w=space=='origin'?cw:Math.max(cw,760);stage.classList.toggle('wide',w>cw);return[w,stage.clientHeight]};
async function attach(f){
  if(!f)return;if(f.size>8<<20){say('That file is over 8 MB.');return}
  try{const r=await fetch(`/file?t=${tab}&name=${encodeURIComponent(f.name)}`,{method:'POST',body:f});const j=await r.json();say(j.said);if(cp)cp.t.focus();else compose()}catch(e){say('The file did not arrive.')}
}
// light or dark: the person's own choice in this browser, otherwise light

let soft=false,shown='';
const light=()=>localStorage.getItem('medium.theme')!=='dark';
function theme(change){
  if(change){soft=true;localStorage.setItem('medium.theme',light()?'dark':'light')}
  const l=light();document.documentElement.dataset.theme=l?'light':'dark';
  document.querySelector('meta[name=theme-color]').content=l?'#fafaf8':'#06141b';
  if(change){chrome();draw()}
}
theme(false);
// a new screen, or the other theme, comes in over the one before it
async function paint(blob,w,h,fade){
  const b=await createImageBitmap(blob);
  const was=$('was');
  if(fade&&img.width&&!matchMedia('(prefers-reduced-motion: reduce)').matches){
    was.width=img.width;was.height=img.height;was.style.width=img.style.width;was.style.height=img.style.height;
    was.getContext('2d').drawImage(img,0,0);was.style.transitionDuration=fade=='slow'?'380ms':'180ms';was.classList.add('on');
  }
  if(img.width!=b.width||img.height!=b.height){img.width=b.width;img.height=b.height}
  img.style.width=w+'px';img.style.height=h+'px';ctx.drawImage(b,0,0);b.close&&b.close();
  if(was.classList.contains('on'))requestAnimationFrame(()=>requestAnimationFrame(()=>was.classList.remove('on')));
}
async function draw(){
  if(drawing){again=true;return}
  drawing=true;
  try{
    const [w,h]=size(),r=await fetch(`/frame?t=${tab}&w=${w}&h=${h}&d=${Math.min(devicePixelRatio||1,2)}${light()?'&l=1':''}`);
    if(r.status==403){location.reload();return}
    if(r.ok){rev=+r.headers.get('X-Rev');const live=+r.headers.get('X-Live');clearTimeout(liveT);if(live&&!document.hidden)liveT=setTimeout(draw,live==2?70:300);
      // a new screen or the other theme fades in slowly; any other change eases in, as a hover does; a moving screen is drawn as it comes
      const at=r.headers.get('X-Space'),fade=soft||(shown&&at!=shown)?'slow':live==2||scrolling?'':'quick';soft=false;shown=at;await paint(await r.blob(),w,h,fade)}
  }catch(e){}
  drawing=false;
  if(again){again=false;draw()}
}
// what stands outside the world: a way home, what the agents say, and on an application a way to ask for a change
function chrome(){
  const s=$('status'),away=space!='origin';s.textContent='';
  const add=(id,t)=>{const e=document.createElement('span');e.id=id;e.textContent=t;s.appendChild(e);return e};
  if(away)add('home','← Home').onclick=()=>act({kind:'go',space:'origin'});
  if(me.role&&me.role!='viewer')add('undo','Undo').onclick=()=>act({kind:'undo'});
  if(away&&me.role&&me.role!='viewer')add('share','Share').onclick=()=>share(space);
  const th=add('theme','');th.title=light()?'Switch to the dark theme':'Switch to the light theme';th.innerHTML=svg(light()?ICON.moon:ICON.sun);th.onclick=()=>theme(true);
  if(busy){add('dot','');if(me.role!='viewer')add('stop','Stop').onclick=()=>act({kind:'stop'}).then(poke)}
  if(note)add('note',note);
  $('chg').style.display=away&&!cp&&me.role&&me.role!='viewer'?'flex':'none';
}
// what the window draws over the world: who builds, what the agents suggest here, workers waiting to be allowed
function closeMenu(){const m=$('menu');if(m)m.remove();removeEventListener('pointerdown',offMenu,true)}
function offMenu(e){if(!e.target.closest||!e.target.closest('#menu'))closeMenu()}
function openMenu(x,y){
  closeMenu();const m=el('div');m.id='menu';
  for(const a of ui.agents||[]){const r=el('div','r'+(a.on?' on':'')+(a.installed?'':' off'));r.append(el('div','l',a.label),el('div','a',a.about));if(a.installed)r.onclick=()=>{closeMenu();act({kind:'agent',name:a.name}).then(poke)};m.append(r)}
  document.body.append(m);m.style.left=Math.max(8,Math.min(innerWidth-268,x-260))+'px';m.style.top=Math.max(8,Math.min(innerHeight-m.offsetHeight-8,y))+'px';
  setTimeout(()=>addEventListener('pointerdown',offMenu,true),0);
}
function side(){
  const key=JSON.stringify([ui.cards,ui.workers,ui.proposals,sugOpen,space]);if(key==uiKey)return;uiKey=key;
  const s=$('side');s.textContent='';
  for(const p of ui.proposals||[]){
    const c=el('div','card prop'),r=el('div','opts'),a=el('button','b on','Accept'),d=el('button','b','Reject');
    c.append(el('div','by',p.by+' proposes'+(p.here?'':' · in '+p.name)),el('div','t',p.note||(p.changes+' change'+(p.changes==1?'':'s'))));
    const say2=ok=>act({kind:'decide',id:p.id,accept:ok}).then(poke);a.onclick=()=>say2(true);d.onclick=()=>say2(false);r.append(a,d);
    if(!p.here){const o=el('button','b','Open');o.onclick=()=>act({kind:'go',space:p.space}).then(poke);r.append(o)}
    c.append(r);s.append(c);
  }
  for(const w of ui.workers||[]){
    const c=el('div','card'),r=el('div','opts'),a=el('button','b on','Allow'),d=el('button','b',"Don't allow");
    const say2=ok=>act({kind:'worker',space:w.space,worker:w.worker,allowed:ok}).then(poke);a.onclick=()=>say2(true);d.onclick=()=>say2(false);
    r.append(a,d);c.append(el('div','t',w.text),r);s.append(c);
  }
  const cs=ui.cards||[];if(!cs.length)return;sugI=Math.min(sugI,cs.length-1);
  if(!sugOpen){const chip=el('div','pill chip',cs.length==1?'✦  1 suggestion':`✦  ${cs.length} suggestions`);chip.onclick=()=>{sugOpen=true;side()};s.append(chip);return}
  const g=cs[sugI],c=el('div','card'),vals={};c.append(el('div','by',g.by+' suggests'),el('div','t',g.text));
  if(g.steps&&g.steps.length){const o=el('ol');for(const t of g.steps)o.append(el('li','',t));c.append(o)}
  for(const f of g.fields||[]){const i=el('input','f');i.placeholder=f.label+(f.hint?' · '+f.hint:'');if(f.secret)i.type='password';i.autocomplete='off';i.oninput=()=>vals[f.name]=i.value;c.append(i)}
  const r=el('div','opts');(g.options||[]).forEach((o,n)=>{const b=el('button','b'+(n?'':' on'),o);b.onclick=()=>act({kind:'suggest',id:g.id,opt:n,vals}).then(poke);r.append(b)});c.append(r);
  const own=el('input','f');own.placeholder=g.input||'Answer in your own words';own.autocomplete='off';
  own.onkeydown=e=>{if(e.key=='Enter'&&own.value.trim())act({kind:'suggest',id:g.id,text:own.value,vals}).then(poke)};c.append(own);
  const x=el('span','lk x','×');x.title='Fold';x.onclick=()=>{sugOpen=false;side()};c.prepend(x);
  const foot=el('div','foot'),sk=el('span','lk','Skip');sk.onclick=()=>act({kind:'skip',id:g.id}).then(poke);foot.append(sk);
  if(cs.length>1){const nx=el('span','lk',`${sugI+1} of ${cs.length}  ›`);nx.onclick=()=>{sugI=(sugI+1)%cs.length;uiKey='';side()};foot.append(nx)}
  c.append(foot);s.append(c);
}
function apply(j){
  me=j;busy=j.busy;ui=j.ui||{};
  if(j.note||Date.now()-said>6000)note=j.note;
  if(cp&&cp.who)cp.who.textContent=(ui.agent||'Auto')+'  ⌄';
  meta(j);side();
}
async function poke(){try{const r=await fetch(`/wait?t=${tab}&r=-1`);if(r.ok)apply(await r.json())}catch(e){}}
// on an application's card: a way to share it, and for an owner a bin; the one question before it goes
// the page's own icons are the engine's (Lineicons, filled), sent with the page; GitHub's is its own mark
const ICON=/*ICONS*/{};
ICON.github={v:'0 0 24 24',d:[[1,'M12 .3a12 12 0 0 0-3.8 23.4c.6.1.8-.3.8-.6v-2c-3.3.7-4-1.6-4-1.6-.6-1.4-1.4-1.8-1.4-1.8-1-.7.1-.7.1-.7 1.2.1 1.8 1.2 1.8 1.2 1 1.8 2.8 1.3 3.5 1 .1-.8.4-1.3.8-1.6-2.7-.3-5.5-1.3-5.5-5.9 0-1.3.5-2.4 1.2-3.2-.1-.3-.5-1.5.1-3.2 0 0 1-.3 3.3 1.2a11.5 11.5 0 0 1 6 0c2.3-1.5 3.3-1.2 3.3-1.2.6 1.7.2 2.9.1 3.2.8.8 1.2 1.9 1.2 3.2 0 4.6-2.8 5.6-5.5 5.9.4.4.8 1.1.8 2.2v3.3c0 .3.2.7.8.6A12 12 0 0 0 12 .3']]};
const svg=i=>{if(!i)return'';const tr=i.flip?` transform="translate(${i.v.split(' ')[2]} 0) scale(-1 1)"`:'';
  return i.s?'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">'+i.d.map(p=>'<path d="'+p[1]+'"/>').join('')+'</svg>'
  :'<svg viewBox="'+i.v+'" fill="currentColor"><g'+tr+'>'+i.d.map(p=>'<path'+(p[0]?' fill-rule="evenodd" clip-rule="evenodd"':'')+' d="'+p[1]+'"/>').join('')+'</g></svg>'};
let binFor=null;
function bin(c){
  const old=$('cardb');
  if(!c){if(old)old.remove();binFor=null;return}
  if(binFor==c.space&&old)return;if(old)old.remove();binFor=c.space;
  const g=el('div');g.id='cardb';
  const sh=el('div');sh.title='Share '+c.name;sh.innerHTML=svg(ICON.share);sh.onclick=()=>{bin(null);share(c.space)};g.append(sh);
  if(c.delete){const b=el('div','del');b.id='bin';b.title='Delete '+c.name;b.innerHTML=svg(ICON.trash);b.onclick=()=>sure(c);g.append(b)}
  const k=c.box[2]/236;Object.assign(g.style,{left:c.box[0]+c.box[2]-(c.delete?78:44)*k+'px',top:c.box[1]+16*k+'px'});
  stage.append(g);
}
function veil(){const o=$('veil');if(o)o.remove();const v=el('div');v.id='veil';v.onclick=e=>{if(e.target==v)v.remove()};document.body.append(v);return v}
function sure(c){
  bin(null);const v=veil();const card=el('div','card'),r=el('div','opts'),y=el('button','b red','Delete'),n=el('button','b','Keep');
  card.append(el('div','t','Delete '+c.name+'?'),el('div','s','It goes for everyone. Undo brings it back.'),r);r.append(y,n);v.append(card);
  n.onclick=()=>v.remove();y.onclick=()=>{v.remove();act({kind:'delete',space:c.space})};
}
// sharing an application: GitHub for an owner, the app as one file, a picture of it
let shareT=0;
async function share(app,kind){
  const j=await act({kind:kind||'share',space:app});const i=j&&j.share;if(!i)return;
  const v=$('veil')&&$('veil').dataset.share==app?$('veil'):veil();v.dataset.share=app;v.textContent='';
  const card=el('div','card'),top=el('div','top'),x=el('span','x','×'),rows=el('div','rows');
  top.append(el('div','t','Share '+i.name));top.append(x);x.onclick=()=>v.remove();card.append(top,rows);v.append(card);
  const foot=el('div','foot'+(i.said?' said':''),i.said||"The app's data goes with it. Secrets and connectors do not.");
  const row=(icon,name,about,go,cls)=>{const r=el(typeof go=='string'?'a':'div','row'+(cls?' '+cls:''));const ic=el('div','ic');ic.innerHTML=svg(ICON[icon]);
    const t=el('div');t.append(el('div','n',name),el('div','a',about));r.append(ic,t);
    if(typeof go=='string'){r.href=go;r.download=''}else if(go)r.onclick=go;rows.append(r);return r};
  if(i.github){
    if(i.working!=null)row('github','Publishing… '+i.working+'s','A private repository of its own on GitHub',null,'off');
    else row('github',i.url?'Update on GitHub':'Publish to GitHub',i.url?i.url.replace('https://',''):'A private repository of its own: the app, a picture, a readme',()=>share(app,'publish'));
  }
  if(i.url)row('link','Copy the link','Copies it and opens the repository',async()=>{let ok=true;try{await navigator.clipboard.writeText(i.url)}catch(e){ok=false}open(i.url,'_blank','noopener');foot.className='foot said';foot.textContent=ok?'Link copied.':i.url});
  row('file','Save as a file','One file anyone can drop on their window','/share?space='+encodeURIComponent(app)+'&what=file');
  row('picture','Copy a picture','A PNG to paste into a message',async()=>{
    foot.className='foot said';foot.textContent='Drawing it…';
    try{const b=await (await fetch('/share?space='+encodeURIComponent(app)+'&what=picture'+(light()?'&l=1':''))).blob();
      try{await navigator.clipboard.write([new ClipboardItem({'image/png':b})]);foot.textContent='Picture copied.'}
      catch(e){const a=el('a');a.href=URL.createObjectURL(b);a.download=app+'.png';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),4000);foot.textContent='Picture saved to your downloads.'}
    }catch(e){foot.textContent='Could not make the picture.'}});
  if(i.delete&&space=='origin')row('trash','Delete '+i.name,'It goes for everyone. Undo brings it back.',()=>sure({space:app,name:i.name}),'red');
  card.append(foot);
  clearTimeout(shareT);if(i.working!=null)shareT=setTimeout(()=>{if($('veil')&&$('veil').dataset.share==app)share(app)},1500);
}
function meta(j){space=j.space;document.title=j.title+' · Medium';chrome()}
function say(t){note=t;said=Date.now();chrome()}
function closeEd(){if(ed){const e=ed;ed=null;e.remove()}}
function openEd(o){
  closeEd();
  const e=document.createElement(o.many?'textarea':'input');e.id='ed';e.value=o.value;
  Object.assign(e.style,{left:o.x-2+'px',top:o.y-1+'px',width:o.w+4+'px',height:o.h+2+'px',fontSize:Math.max(o.size,16>o.size&&'ontouchstart' in window?16:o.size)+'px',color:o.ink,background:o.bg});
  stage.appendChild(e);ed=e;e.focus();e.select&&e.select();
  let done=false;
  const end=k=>{if(done)return;done=true;const v=e.value;closeEd();act(k=='cancel'?{kind:'cancel'}:{kind:'type',text:v})};
  e.addEventListener('keydown',x=>{if(x.key=='Escape')end('cancel');else if(x.key=='Enter'&&(!o.many||x.metaKey||x.ctrlKey)){x.preventDefault();end()}});
  e.addEventListener('blur',()=>end());
}
// asking: typed where the window types it. On the home screen that is its prompt, in the middle of the page;
// on an application, a card of the same shape that comes up when called for.
function closeAsk(keep){
  if(!cp)return;const c=cp;cp=null;draft=keep?c.t.value:'';c.el.remove();
  if(c.home)act({kind:'composed'});
  chrome();
}
function sendAsk(){const v=cp?cp.t.value.trim():'';if(!v)return;closeAsk(false);act({kind:'ask',text:v})}
function openAsk(j){
  const words=j.ask||(cp?cp.t.value:draft);
  if(cp){const c=cp;cp=null;c.el.remove()}
  const t=document.createElement('textarea');t.className='say';t.placeholder='Describe what you want to build or change…';t.value=words;
  let box=t,go=null,who=null;
  if(j.box){
    const [x,y,w]=j.box,k=j.k;t.classList.add('home');
    Object.assign(t.style,{left:x+24*k+'px',top:y+19*k+'px',width:w-48*k+'px',height:44*k+'px',fontSize:15.5*k+'px'});
    stage.appendChild(t);
  }else{
    box=document.createElement('div');box.id='composer';box.appendChild(t);
    const row=document.createElement('div');row.className='row';
    row.innerHTML='<span class="plus" title="Attach a file">+</span><span>Change this app</span><span class="who"></span><span class="go">↑</span>';
    box.appendChild(row);document.body.appendChild(box);
    row.querySelector('.plus').onclick=()=>$('pick').click();go=row.querySelector('.go');go.onclick=sendAsk;
    who=row.querySelector('.who');who.textContent=(ui.agent||'Auto')+'  ⌄';who.onclick=()=>{const b=who.getBoundingClientRect();openMenu(b.right,b.top-150)};
  }
  cp={el:box,t,home:!!j.box,send:j.send||null,who};
  const ready=()=>{if(go)go.classList.toggle('on',!!t.value.trim())};ready();t.oninput=ready;
  t.onkeydown=e=>{e.stopPropagation();if(e.key=='Escape')closeAsk(false);else if(e.key=='Enter'&&!e.shiftKey){e.preventDefault();sendAsk()}};
  t.onblur=()=>setTimeout(()=>{if(cp&&cp.t==t&&!t.value.trim()&&document.activeElement!=t&&!(cp.el!=t&&cp.el.contains(document.activeElement)))closeAsk(false)},150);
  t.focus();t.setSelectionRange(t.value.length,t.value.length);chrome();
}
const compose=()=>act({kind:'compose'});
function act(o){
  queue=queue.then(async()=>{
    try{
      const r=await fetch('/do',{method:'POST',body:JSON.stringify({t:tab,...o})});
      if(r.status==403){location.reload();return}
      const j=await r.json();
      if(j.copy){try{await navigator.clipboard.writeText(j.copy)}catch(e){prompt('Copy this link and send it to them. Whoever opens it sits here as that member.',j.copy)}}
      if(j.said)say(j.said);
      if(j.title){if(cp&&j.space!=space)closeAsk(true);meta(j)}
      if('hand' in j)img.style.cursor=j.hand?'pointer':'default';
      if('card' in j)bin(j.card);else if(j.changed&&o.kind!='hover')bin(null);
      if(j.edit)openEd(j.edit);
      if(j.changed)await draw();
      if('ask' in j)openAsk(j);
      if(j.menu){const b=img.getBoundingClientRect();openMenu(b.left+j.menu[0]+j.menu[2]+24,b.top+j.menu[1]+j.menu[3]+12)}
      return j;
    }catch(e){}
  });
  return queue;
}
const at=e=>{const b=img.getBoundingClientRect();return{x:e.clientX-b.left,y:e.clientY-b.top}};
let last=null,hov=0,wheel=0,wheelAt=null,wheelT=0,dragT=0;
stage.addEventListener('pointerdown',e=>{
  if(e.target!=img)return;
  const l=last={x:e.clientX,y:e.clientY,t:e.pointerType,moved:0,known:false,drag:null,held:null};
  stage.setPointerCapture&&stage.setPointerCapture(e.pointerId);
  // a finger held still on an application's card on the home screen opens what can be done with it: share, delete
  if(e.pointerType!='mouse'&&space=='origin'&&me.role!='viewer'){const p=at(e);setTimeout(()=>{if(last==l&&l.moved<=8&&!l.drag)l.held=act({kind:'hover',...p}).then(j=>{const c=j&&j.card;if(c){bin(null);share(c.space)}return c})},550)}
  // what came down on something that drags is a drag; the answer may arrive after the pointer has moved on
  l.down=act({kind:'down',...at(e)}).then(j=>{l.known=true;l.drag=j&&j.drag||null;return l.drag});
});
stage.addEventListener('pointermove',e=>{
  const l=last;
  if(l&&e.buttons){
    const dy=l.y-e.clientY;l.moved+=Math.abs(dy)+Math.abs(l.x-e.clientX);l.x=e.clientX;l.y=e.clientY;
    if(l.drag){if(Date.now()-dragT>70){dragT=Date.now();act({kind:'drag',id:l.drag,...at(e)})}}
    else if(l.known&&l.t!='mouse'&&l.moved>8){roll(at(e),dy);flick.push([performance.now(),dy]);flick=flick.filter(f=>performance.now()-f[0]<100)}
    return;
  }
  if(e.pointerType=='mouse'&&e.target==img&&Date.now()-hov>90){hov=Date.now();act({kind:'hover',...at(e)})}
});
stage.addEventListener('pointerup',e=>{
  const l=last,p=at(e);if(!l)return;last=null;
  if(l.t!='mouse'&&l.moved>8&&!l.drag&&flick.length>1){const ms=Math.max(performance.now()-flick[0][0],16),v=flick.reduce((a,f)=>a+f[1],0)/ms;flick=[];if(Math.abs(v)>0.2)roll(p,v*320)}
  if(l.held){l.held.then(c=>{if(!c&&l.moved<=8)act({kind:'press',...p})});return}
  // the arrow drawn in the home prompt sends what is typed there
  const s=cp&&cp.send;if(s&&l.moved<=8&&p.x>=s[0]&&p.y>=s[1]&&p.x<=s[0]+s[2]&&p.y<=s[1]+s[3]&&cp.t.value.trim()){sendAsk();return}
  l.down.then(id=>{if(id&&l.moved>3)act({kind:'drag',id,...p});else if(l.moved<=8)act({kind:'press',...p})});
});
stage.addEventListener('pointercancel',()=>{last=null});
stage.addEventListener('contextmenu',e=>{if(last&&last.t!='mouse')e.preventDefault()});
addEventListener('keydown',e=>{
  const t=e.target.tagName;if(t=='INPUT'||t=='TEXTAREA')return;
  if(e.key.length>1&&!['Enter','Escape','ArrowUp','ArrowDown','ArrowLeft','ArrowRight','Backspace','Delete','Tab'].includes(e.key))return;
  const cmd=e.metaKey||e.ctrlKey;if(cmd&&'rltwnq'.includes(e.key.toLowerCase()))return;
  if(e.key=='/'&&!cmd&&me.role!='viewer'){e.preventDefault();compose();return}
  if(cmd&&e.key.toLowerCase()=='z'&&!e.shiftKey){e.preventDefault();if(me.role!='viewer')act({kind:'undo'});return}
  act({kind:'key',key:e.key,cmd,shift:e.shiftKey,alt:e.altKey});
});
// scrolling glides, as Lenis does on the web: the wheel or a flick says where to go, and each frame covers a
// part of what is left, so the page slows into place instead of jumping (none of it with reduced motion)
let goal=0,gliding=false,scrolling=false,flick=[];
function roll(p,dy,now){if(cp&&cp.home)closeAsk(true);wheelAt=p;if(now||matchMedia('(prefers-reduced-motion: reduce)').matches){act({kind:'scroll',...p,dy});return}goal+=dy;if(!gliding)glide()}
async function glide(){
  gliding=scrolling=true;let t=performance.now();
  while(Math.abs(goal)>0.5){
    await new Promise(r=>{let d=0;const go=()=>{if(!d){d=1;r()}};requestAnimationFrame(go);setTimeout(go,16)});
    const n=performance.now(),dt=Math.min(n-t,100)/1000;t=n;
    let step=goal*(1-Math.exp(-dt*7.5));if(Math.abs(goal)<4||Math.abs(step)<1)step=Math.abs(goal)<1?goal:Math.sign(goal)*Math.min(Math.abs(goal),1.5);
    goal-=step;const j=await act({kind:'scroll',...wheelAt,dy:step});if(!j||!j.changed)goal=0;
  }
  gliding=scrolling=false;
}
stage.addEventListener('wheel',e=>{e.preventDefault();roll(at(e),e.deltaY)},{passive:false});
$('chg').onclick=compose;$('pick').onchange=e=>{attach(e.target.files[0]);e.target.value=''};
addEventListener('dragover',e=>e.preventDefault());addEventListener('drop',e=>{e.preventDefault();attach(e.dataTransfer.files[0])});
addEventListener('resize',()=>{closeEd();closeAsk(true);draw()});
(async function wait(){
  for(;;){
    try{
      const r=await fetch(`/wait?t=${tab}&r=${rev}&b=${busy?1:0}`);
      if(r.status==403){location.reload();return}
      const j=await r.json();
      if(j.name&&!localStorage.getItem('medium-welcomed')){localStorage.setItem('medium-welcomed','1');say('Welcome, '+j.name+'. '+(j.role=='viewer'?'Open an application to use it.':'Type what you want to build.'))}
      apply(j);
      if(j.rev!=rev)await draw();
    }catch(e){await new Promise(r=>setTimeout(r,2000))}
  }
})();
draw().then(async()=>{
  // #perf: how long this browser takes to fetch and paint a screen, and to answer the pointer; told to the server's terminal
  if(location.hash!='#perf')return;
  const [w,h]=size(),d=Math.min(devicePixelRatio||1,2),m=a=>{a.sort((x,y)=>x-y);return Math.round(a[a.length>>1])};
  const f=[],pt=[],hv=[];
  for(let i=0;i<12;i++){let t=performance.now();const r=await fetch(`/frame?t=${tab}&w=${w}&h=${h}&d=${d}`),b=await r.blob();f.push(performance.now()-t);t=performance.now();await paint(b,w,h);pt.push(performance.now()-t)}
  for(let i=0;i<12;i++){const t=performance.now();await fetch('/do',{method:'POST',body:JSON.stringify({t:tab,kind:'hover',x:40+i*30,y:300})});hv.push(performance.now()-t)}
  const text=`${navigator.userAgent.includes('Chrome')?'Chrome':navigator.userAgent.includes('Safari')?'Safari':'other'} ${w}x${h} at ${d}: frame fetch ${m(f)} ms, paint ${m(pt)} ms, pointer ${m(hv)} ms`;
  say(text);act({kind:'perf',text});
});
</script></body></html>"##;
