//! Deep building: each builder answers with its whole region as one program (a batch of operations) that
//! the engine checks in milliseconds and sends back once with exact problems; a builder may instead split
//! its region and the engine starts a builder for each part; and a critic looks at the finished picture and
//! the audits and returns fixes, round after round, until both audits are clean.
use crate::{BUILD_RULES, WINDOW_SIZES, audit, audit_one, behaviour, empty_for, look, open, see};
use medium_kernel::{Ambient, KINDS, Reject, World, apply_batch, project_in};
use serde_json::{Value as J, json};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

/// How deep regions may be split (the planner's leaves are depth 1).
pub const MAX_DEPTH: u8 = 3;
/// Region builders per request, splits included; repairs are not counted.
pub const BUDGET: usize = 16;
/// Finisher groups considered in a pass, scheduled in bounded batches.
const MAX_GROUPS: usize = 8;

pub fn parallelism() -> usize {
    // Background workers already own a runner slot. Avoid multiplying fan-out.
    if crate::ON_BEHALF.with(|worker|worker.borrow().is_some()){return 1}
    medium_store::scheduler::ceiling()
}

/// Critic rounds at most.
pub const CRITIC_ROUNDS: usize = 3;
/// Seconds a builder may take before it is stopped. A model writes about 48 tokens a second, so a large
/// part (4,500 tokens and up) needs 100 s and more: at the old limit of 100 s such a part was stopped while
/// it was being written, paid for, and started again from nothing, up to three times (16 December 2026).
/// A run that has stalled for good is covered by the second run started beside it (`HEDGE_SECS`).
pub const BUILDER_SECS: u64 = 200;
/// Seconds a finisher may take: what it adds is smaller, and the person is looking at a finished application.
pub const FINISHER_SECS: u64 = 150;
/// How many times a stalled builder is started again (a stall does not use up the repair round).
pub const STALL_RETRIES: u8 = 2;
/// A builder that has not answered after this long gets a second run beside it, when nothing else waits for
/// the place: nearly every answer is in by then, and a stalled run never answers.
pub const HEDGE_SECS: u64 = 100;
/// How many times a refused program goes back to its builder. A repair is a patch of a few operations.
pub const REPAIRS: u8 = 2;
/// Seconds a critic round may take. Rounds that answer take 15 to 20 s; one that stalls never answers, and
/// used to hold a finished application back for five minutes. A round that runs out ends the critic.
pub const CRITIC_SECS: u64 = 75;

/// The operations in an answer's ops_json: the first JSON value in it, so trailing words do not lose a
/// good program. None unless it is a list.
pub fn ops_in(raw: &str) -> Option<Vec<J>> {
    let first = |t: &str| serde_json::Deserializer::from_str(t).into_iter::<J>().next().map(|r| r.map_err(|e| (e.line(), e.column())));
    let raw = raw.trim();
    match first(raw)? {
        Ok(J::Array(a)) => Some(a),
        Ok(_) => None,
        // a long program written inside a string often miscounts one bracket deep in an expression: try
        // taking one closing bracket out, or putting one in, shortly before where reading failed
        Err((1, col)) => {
            let at = raw.char_indices().nth(col.saturating_sub(1)).map_or(raw.len(), |c| c.0);
            let from = raw[..at].char_indices().rev().take(60).last().map_or(0, |c| c.0);
            let ok = |t: &str| match first(t) { Some(Ok(J::Array(a))) if a.iter().all(J::is_object) => Some(a), _ => None };
            for (i, c) in raw[from..at.min(raw.len())].char_indices().rev().map(|(i, c)| (i + from, c)) {
                if c == ']' || c == '}' {
                    if let Some(a) = ok(&format!("{}{}", &raw[..i], &raw[i + 1..])) {
                        return Some(a);
                    }
                }
            }
            for i in (from..=at.min(raw.len())).rev().filter(|i| raw.is_char_boundary(*i)) {
                for c in [']', '}'] {
                    if let Some(a) = ok(&format!("{}{c}{}", &raw[..i], &raw[i..])) {
                        return Some(a);
                    }
                }
            }
            None
        }
        Err(_) => None,
    }
}

/// Fields the engine does not know (a builder may write "placeholder" or "border" by habit) are taken out
/// rather than refused, so one invented field does not cost a whole round. Returns what was dropped.
pub fn drop_unknown_fields(ops: &mut [J]) -> Vec<String> {
    let mut dropped = vec![];
    crate::mend::tidy(ops);
    for o in ops.iter_mut() {
        let id = o["id"].as_str().unwrap_or("").to_string();
        let key = match o["op"].as_str() { Some("create") => "node", Some("patch") | Some("use") => "fields", _ => continue };
        if let Some(m) = o.get_mut(key).and_then(J::as_object_mut) {
            // an icon the set does not have is drawn as the nearest one that it does, not sent back for repair
            if m.get("kind").and_then(J::as_str) == Some("icon") {
                if let Some(name) = m.get("name").and_then(J::as_str).filter(|n| medium_kernel::icons::get(n).is_none()).map(str::to_string) {
                    m.insert("name".into(), json!(crate::mend::near(&name)));
                    dropped.push(format!("{id}.name ({name})"));
                }
            }
            let bad: Vec<String> = m.keys().filter(|k| !medium_kernel::FIELDS.contains(&k.as_str())).cloned().collect();
            for k in bad {
                m.remove(&k);
                dropped.push(format!("{id}.{k}"));
            }
        }
    }
    dropped
}

const CRITIC_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["done","verdict","missing","improve","ops_json"],"properties":{
 "done":{"type":"boolean"},"missing":{"type":"array","items":{"type":"integer"}},"improve":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["region","what"],"properties":{"region":{"type":"string"},"what":{"type":"string"}}}},"verdict":{"type":"string"},"ops_json":{"type":"string"}}}"#;

const OPS_FORMAT: &str = "Operations, written short, as JSON objects in one array. An entity: {\"id\": ID, \"kind\": K, \"in\": GROUP, ...its fields} (no \"op\", no \"space\", no \"node\" wrapper: the engine adds them). A part: {\"id\": ID, \"name\": PART, \"fields\": {\"in\": GROUP, \"grow\": 1}, \"args\": {PARAM: value}} places the part as the group ID (its outputs are member entities, read as [\"@\", \"ID.member\", \"value\"]). A group must come before what goes in it. Members of a layout group need no x or y. A state is {\"id\": ID, \"kind\": \"state\", \"value\": V} and may take \"shape\". Write compact JSON on one line, with no spaces after commas or colons and no line breaks: every character you write is time the person waits.";

/// A region a builder is given: where it sits, how big it is, and what goes in it.
#[derive(Clone, Debug)]
pub struct Region {
    pub id: String,
    pub title: String,
    pub role: String,
    pub brief: String,
    /// A strip (toolbar, header, tabs, footer): no panel, fits its height, does not scroll.
    pub strip: bool,
    pub screen: Option<String>,
    pub size: [f64; 2],
    pub slope: [f64; 2],
    pub depth: u8,
    /// Its contract: the shared data it reads or writes, as the planner listed them. Empty when not said.
    pub uses: Vec<String>,
}

impl Region {
    /// The prefix every id this region's builder creates must start with.
    pub fn tag(&self) -> String {
        format!("{}_", self.id.strip_prefix("r_").unwrap_or(&self.id))
    }
}

/// What every builder and the critic share.
/// A builder's name: a short friendly one a person can tell apart at a glance, instead of the harness's name
/// and a number. The window shows it on that builder's cursor and in the activity list.
pub fn friendly(n: usize) -> String {
    const NAMES: [&str; 16] = ["ada", "milo", "nova", "juno", "remy", "iris", "otto", "luna", "theo", "maya", "hugo", "zoe", "nico", "lena", "finn", "ruby"];
    if n < NAMES.len() { NAMES[n].to_string() } else { format!("{}{}", NAMES[n % NAMES.len()], n / NAMES.len() + 1) }
}

#[derive(Clone)]
pub struct Ctx {
    pub space: String,
    pub text: String,
    pub agent: String,
    pub dir: PathBuf,
    pub ask: i64,
    /// The region tree, shared data, screens and workers, in words.
    pub context: String,
    pub vocabulary: String,
    /// Everything the request asked for, one checkable sentence each, as the planner listed them.
    pub needs: Vec<String>,
    /// The smaller model builders start on, when one is set apart for them; None is the planner's own.
    /// The shared data, each with its id, shape, sample and what it is about.
    pub data: Vec<J>,
    pub build_model: Option<String>,
    /// The model that plans and reviews, which also takes what defeated a builder.
    pub think_model: Option<String>,
}

/// The vocabulary a builder needs when it cannot run discover: kinds, parts, icons and the building rules.
pub fn vocabulary(w: &World) -> String {
    let rules = BUILD_RULES.split_once("\n- ").map_or(BUILD_RULES.to_string(), |x| format!("- {}", x.1));
    let kinds: Vec<String> = KINDS.iter().map(|(k, d)| format!("{k}: {d}")).collect();
    let parts: Vec<String> = w.library.iter().filter(|(_, v)| v["type"] == "part").map(|(k, v)| {
        let shapes = v.get("param_shapes").filter(|s| s.as_object().is_some_and(|m| !m.is_empty())).map_or(String::new(), |s| format!(" shapes {s}"));
        format!("{k}({}){shapes}: {}", v["params"].as_array().into_iter().flatten().filter_map(J::as_str).collect::<Vec<_>>().join(", "), v["description"].as_str().unwrap_or("").chars().take(140).collect::<String>())
    }).collect();
    let ops: Vec<String> = medium_kernel::expr::OPS.iter().map(|o| format!("{}: {}", o.0, o.4)).collect();
    format!("{OPS_FORMAT}\n\nEntity kinds:\n{}\n\nFields an entity may have (no others): {}\n\nExpressions are [\"operator\", arguments...]; a literal list is [\"list\", ...]; [\"@\", \"entity\", \"field\"] reads another entity; [\"if\", cond, then, else]; [\"map\"|\"filter\", list, \"name\", body] with [\"var\", \"name\"]; [\"item\"] and [\"index\"] inside a repeated group; [\"time\"] is the viewer's clock in seconds, for motion only, never for dates. Dates are text written YYYY-MM-DD and compare with lt and gt: [\"today\"] is today's date and [\"today\", 30] the date 30 days on; [\"days\", a, b] is the whole days from a to b; show a date with [\"date\", d] (Dec 18), [\"date\", d, \"long\"] (Dec 18, 2026) or [\"date\", d, \"month\"] (December 2026), never as raw YYYY-MM-DD; \"this month\" is [\"starts\", d, [\"slice\", [\"today\"], 0, 7]]; overdue is [\"lt\", due, [\"today\"]]. Write sample dates near today's date. Make new ids from counts, for example [\"cat\", \"m\", [\"len\", list]]. The only operators: {}\n\nBehaviour: \"action\" runs on click: [\"set\", \"state id\", expr], [\"do\", step, step...], [\"if\", cond, step, step], [\"run\", \"worker id\", prompt], [\"stop\", \"worker id\"], [\"go\", \"space\"]. \"edit\" is the id of a state, as plain text (\"edit\": \"draft\"), never an expression: the person types into the text and the state holds what they type. A text with edit usually shows that state: \"text\": [\"@\", \"draft\", \"value\"]. \"drag\" and \"tick\" are written exactly like action (a list starting with set, do or if; never true, an object or [\"drag\", ...]). \"drag\" runs while the person holds that entity and moves: inside it [\"pointer\", \"x\"] and [\"pointer\", \"y\"] are the pointer's place within that entity's own box, so a full-size transparent rect over a court with \"drag\": [\"set\", \"paddle_x\", [\"max\", 0, [\"min\", 500, [\"pointer\", \"x\"]]]] moves a paddle. \"tick\" runs about thirty times a second while the space is open, for motion and simulation only, with [\"dt\"] the seconds since the last step: [\"do\", [\"set\", \"x\", [\"+\", [\"@\", \"x\", \"value\"], [\"*\", [\"@\", \"vx\", \"value\"], [\"dt\"]]]], ...]; every step of one tick reads the states as they were before it, so compute the next position once and use the same expression wherever it is needed, and gate motion on a bool state the person starts and stops. Things that move read those states in their x and y. Reading a record that is not there is a fault: give get what to show instead, as a third argument: [\"get\", [\"get\", list, [\"find\", ...], [\"list\"]], 1, \"\"].\n\nParts, placed with use: {}\n\nIcon names: {}\n\n{rules}", kinds.join("\n"), medium_kernel::FIELDS.join(", "), ops.join(" | "), parts.join(" | "), medium_kernel::icons::names().collect::<Vec<_>>().join(" "))
}

/// Each region's size at the standard window and how it grows with the window: (size at 900 × 540, change
/// per unit of window). In a tree of fixed sizes and grow shares a region's size is a straight line in the window's.
pub fn measure(w: &World, space: &str, screen: Option<&str>, ids: &[String]) -> HashMap<String, ([f64; 2], [f64; 2])> {
    let fonts = medium_render::Fonts::system();
    let mut copy = w.clone();
    if let (Some(s), Some(J::Object(m))) = (screen, copy.spaces.get_mut(space)) {
        if let Some(J::Object(st)) = m.get_mut("screen") {
            st.insert("value".into(), json!(s));
        }
    }
    let small = [medium_render::FRAME.0, medium_render::FRAME.1];
    let large = [small[0] + 1000.0, small[1] + 1000.0];
    let at = |window: [f64; 2]| copy.space(space).ok().and_then(|n| project_in(n, &copy.library, 0.0, &fonts, &Ambient { window, ..Default::default() }).ok());
    let mut out = HashMap::new();
    if let (Some(p), Some(q)) = (at(small), at(large)) {
        for id in ids {
            let size = |p: &medium_kernel::Projection| p.index.get(id).and_then(|&e| p.bounds(e)).map(|b| [(b[2] - b[0]).floor(), (b[3] - b[1]).floor()]);
            if let (Some(a), Some(b)) = (size(&p), size(&q)) {
                let k = |i: usize| ((b[i] - a[i]) / 1000.0 * 1000.0).round() / 1000.0;
                out.insert(id.clone(), (a, [k(0), k(1)]));
            }
        }
    }
    out
}

/// A size that does not change with the window is a number; one that does reads the window.
pub fn pinned(at_small: f64, slope: f64, axis: &str) -> J {
    let base = if axis == "w" { medium_render::FRAME.0 } else { medium_render::FRAME.1 };
    if slope.abs() < 0.001 { json!(at_small) } else { json!(["+", ((at_small - slope * base) * 10.0).round() / 10.0, ["*", slope, ["window", axis]]]) }
}

/// One bar of a skeleton: a soft block whose opacity breathes, each a little after the one before, so the
/// eye reads "arriving" rather than "broken". `share` of the row is the bar; the rest stays empty.
fn bone(space: &str, id: &str, holder: &str, n: usize, h: f64, share: f64) -> Vec<J> {
    let pulse = json!(["+", 0.16, ["*", 0.08, ["sin", ["-", ["*", ["time"], 3.2], n as f64 * 0.55]]]]);
    let row = format!("{id}_r");
    vec![
        json!({"op": "create", "space": space, "id": row, "node": {"kind": "group", "in": holder, "layout": "row", "h": h}}),
        json!({"op": "create", "space": space, "id": id, "node": {"kind": "group", "in": row, "layout": "row", "h": h, "grow": (share * 100.0).round().max(1.0), "radius": (h / 2.0).min(6.0), "fill": ["ink3"], "opacity": pulse}}),
        json!({"op": "create", "space": space, "id": format!("{id}_e"), "node": {"kind": "group", "in": row, "layout": "row", "h": h, "grow": ((1.0 - share) * 100.0).round().max(0.0)}}),
    ]
}

/// The section name appears before its contents. A person
/// watching sees the shape of what is coming, not the builders' working text. It shows while the state
/// `waiting` lists the region. (`ph_ID_s` still receives the builder's latest step, for anyone who looks.)
pub fn placeholder_ops(space: &str, id: &str, title: &str, _brief: &str, strip: bool) -> Vec<J> {
    let ph = format!("ph_{id}");
    let mut ops = vec![
        json!({"op": "create", "space": space, "id": format!("{ph}_s"), "node": {"kind": "state", "value": "waiting for its builder"}}),
        json!({"op": "create", "space": space, "id": ph, "node": {"kind": "group", "in": id, "layout": "column", "gap": if strip { 0 } else { 12 }, "grow": 1, "justify": if strip { "center" } else { "start" }, "show": ["contains", ["@", "ph_waiting", "value"], id]}}),
    ];
    if strip {
        ops.extend(bone(space, &format!("{ph}_b0"), &ph, 0, 14.0, 0.28));
    } else {
        let caption=section(title,id);
        ops.push(json!({"op":"create","space":space,"id":format!("{ph}_label"),"node":{
            "kind":"text","in":ph,"text":caption,"size":14,"weight":600,"color":["ink2"]}}));
        for (n, (h, share)) in [(10.0, 0.92), (10.0, 0.78), (10.0, 0.86), (10.0, 0.52)].into_iter().enumerate() {
            ops.extend(bone(space, &format!("{ph}_b{n}"), &ph, n, h, share));
        }
    }
    ops
}

fn ident(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(16).collect();
    let t = t.trim_matches('_').to_string();
    if t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) { t } else { format!("p{t}") }
}

/// The shared data in words, in place of {DATA} in the context. A region with a contract is shown what it
/// reads and writes in full and the rest by name and fields only: a builder that loads only what its job
/// needs has less to get wrong (after the Interpretable Context Methodology's stage contracts: name the
/// inputs, and name what is not to be loaded). Without a contract, everything is shown.
pub fn with_data(ctx: &Ctx, uses: Option<&[String]>) -> String {
    let id = |d: &J| d["id"].as_str().unwrap_or("").to_string();
    let mine = |d: &&J| uses.is_none_or(|u| u.is_empty() || u.contains(&id(d)));
    let full: Vec<&J> = ctx.data.iter().filter(mine).collect();
    let rest: Vec<String> = ctx.data.iter().filter(|d| !mine(d)).map(|d| {
        let fields = d["shape"].as_array().and_then(|s| if s.first() == Some(&json!("list")) { s.get(1).and_then(J::as_array) } else { Some(s) }).filter(|s| s.first() == Some(&json!("row"))).map(|s| s[1..].iter().filter_map(|f| f.get(0).and_then(J::as_str)).collect::<Vec<_>>().join(", "));
        match fields {
            Some(f) => format!("{} ({}; fields: {f})", id(d), d["about"].as_str().unwrap_or("")),
            None => format!("{} ({})", id(d), d["about"].as_str().unwrap_or("")),
        }
    }).collect();
    let note = if rest.is_empty() { format!("Shared data, already holding sample records: {}", J::Array(full.into_iter().cloned().collect())) } else { format!("Your region's data, already holding sample records: {}. Other shared data exists and is not your region's to load; use one only if your brief truly needs it: {}", J::Array(full.into_iter().cloned().collect()), rest.join("; ")) };
    ctx.context.replacen("{DATA}", &note, 1)
}

fn region_prompt(name: &str, ctx: &Ctx, r: &Region, can_split: bool, repair: &str) -> String {
    let grows = match r.slope { k if k[0] > 0.0 && k[1] > 0.0 => ", grows both ways in a larger window", k if k[0] > 0.0 => ", grows wider in a larger window", k if k[1] > 0.0 => ", grows taller in a larger window", _ => "" };
    let kind_note = if r.strip { "It is a strip: no panel of its own, and its content must fit its height exactly (one row, centred)." } else { "It is already a panel with padding, and it scrolls inside its box when content runs taller, so a long list of repeated rows may run on below; everything else must fit the region's height, nothing may be wider than the region, and the engine refuses a program whose content is sliced by the region's edge." };
    let split = if can_split {
        "\n\nOr, instead of a program, answer with one JSON object {\"kind\": \"split\", \"split_layout\": ..., \"parts\": [...]} when the region holds several distinct pieces of interface that are each rich (for example a header, a long list and a composer): split_layout says how the parts sit (column stacks them, row puts them side by side), and parts holds 2 to 4, each with a short name, a title, a concrete brief (what it shows, what a person can do, which data it reads and writes), fixed (its size in pixels along split_layout, for a strip such as a header about 44, or 0) and grow (1 to 4, the share of the remaining room when fixed is 0), strip, and newest_last (true only for a part whose newest content is added at the bottom, such as a message list: it opens at its end and follows new content). The engine makes the parts and gives each to its own builder. Prefer build; split only what one program cannot do well. Each part is an object with the fields name, title, brief, fixed, grow, strip and newest_last."
    } else {
        ""
    };
    format!("{vocabulary}\n\n{context}\n\nThe application '{space}' is being built for this request: {text}\n\nYou are '{name}', building one region of it. Your region: '{id}', {title} ({role}), {w} × {h} pixels at the standard 900 × 540 window{grows}. {kind_note} Lay content out with layout groups and let the main element take spare room with grow, not fixed widths. Brief: {brief}{screen}\n\nAnswer with ONE program and nothing else: a JSON array of operations (usually 20 to 40: use repeated groups for lists rather than writing rows out) that builds the whole region at once, finished: real content from the shared data, every control working, icons, hover and focus states. No words before or after the array, no code fence. You run no commands and read no files: everything you need is here, and the engine checks your operations in milliseconds and sends back exact problems. Rules: every id starts with '{tag}'; everything except states sits inside '{id}' (its \"in\" is '{id}' or a group you create); do not change shared data, other regions or the engine's placeholders (ids starting with ph_).{split}{repair}",
        space = ctx.space, text = ctx.text, id = r.id, title = r.title, role = r.role, w = r.size[0], h = r.size[1], brief = r.brief,
        screen = r.screen.as_ref().map_or(String::new(), |s| format!(" It shows on the screen '{s}'.")), tag = r.tag(), context = with_data(ctx, Some(&r.uses)), vocabulary = ctx.vocabulary)
}

/// The states of a space by exact id, for a builder whose program named one that is not there.
pub fn states_note(w: &World, space: &str) -> String {
    let ids: Vec<&str> = w.space(space).ok().into_iter().flat_map(|n| n.iter()).filter(|(k, n)| n["kind"] == "state" && !k.starts_with("ph_")).map(|(k, _)| k.as_str()).take(160).collect();
    if ids.is_empty() {
        return String::new();
    }
    format!("\nThe states that exist in the space now, by exact id (read or set one of these, or create the state you need in your own program under your own prefix; never guess the id of another region's state): {}", ids.join(", "))
}

/// Whether a stored entity (or a projected copy of one) sits inside `group`, by its `in` chain.
fn inside(nodes: &serde_json::Map<String, J>, id: &str, group: &str) -> bool {
    let mut at = Some(id.split('.').next().unwrap_or(id).to_string());
    for _ in 0..64 {
        let Some(i) = at else { return false };
        if i == group {
            return true;
        }
        at = nodes.get(&i).and_then(|n| n["in"].as_str()).map(str::to_string);
    }
    false
}

/// A world with this screen showing and every placeholder hidden, as the region will look when built.
fn as_built(w: &World, space: &str, screen: Option<&str>) -> World {
    let mut copy = w.clone();
    if let Some(J::Object(m)) = copy.spaces.get_mut(space) {
        if let (Some(s), Some(J::Object(st))) = (screen, m.get_mut("screen")) {
            st.insert("value".into(), json!(s));
        }
        if let Some(J::Object(st)) = m.get_mut("ph_waiting") {
            st.insert("value".into(), json!(["list"]));
        }
    }
    copy
}

/// Every `["set", id, ...]` target inside an expression.
fn set_targets(e: &J, out: &mut Vec<String>) {
    if let Some(a) = e.as_array() {
        if a.first().and_then(J::as_str) == Some("set") {
            out.extend(a.get(1).and_then(J::as_str).map(str::to_string));
        }
        a.iter().for_each(|x| set_targets(x, out));
    }
}

/// Every entity an expression reads with `["@", id, field]`.
fn reads(e: &J, out: &mut Vec<String>) {
    if let Some(a) = e.as_array() {
        if a.first().and_then(J::as_str) == Some("@") {
            out.extend(a.get(1).and_then(J::as_str).map(str::to_string));
        }
        a.iter().for_each(|x| reads(x, out));
    }
}

/// Ticks used to copy state. A tick runs only in the window's own copy of the world and is never stored,
/// while a click is committed against the stored world: an action that reads a state a tick fills in reads
/// the stale stored value. Returns (the entity with the tick, the state, the control whose action reads it).
pub fn stale_ticks(nodes: &serde_json::Map<String, J>) -> Vec<(String, String, String)> {
    let mut read_by: HashMap<String, String> = HashMap::new();
    for (id, n) in nodes {
        for f in ["action", "edit"] {
            let mut r = vec![];
            reads(&n[f], &mut r);
            for s in r {
                read_by.entry(s).or_insert_with(|| id.clone());
            }
        }
    }
    let mut out = vec![];
    for (id, n) in nodes {
        let mut t = vec![];
        set_targets(&n["tick"], &mut t);
        t.sort();
        t.dedup();
        for s in t {
            if let Some(by) = read_by.get(&s) {
                out.push((id.clone(), s, by.clone()));
            }
        }
    }
    out.sort();
    out
}

const TICK_HINT: &str = "a tick runs only in the window and is never stored, so that action reads the old stored value. Do not copy or sync state with a tick: read the source directly in the action (for example the selected id from the shared state), or give the state a value that is an expression, or set it in the action that changes the source";

/// The stored entities a report of problems names, so that a repair sees what it is changing.
fn named_in(w: &World, space: &str, report: &J) -> String {
    let Ok(nodes) = w.space(space) else { return String::new() };
    let text = report.to_string();
    let words: std::collections::HashSet<&str> = text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.').map(|t| t.split('.').next().unwrap_or(t)).collect();
    // with the group each one sits in, whose size is often what has to change
    let mut ids: Vec<&str> = nodes.keys().map(String::as_str).filter(|k| words.contains(k)).collect();
    ids.extend(ids.clone().into_iter().filter_map(|k| nodes[k]["in"].as_str()));
    ids.sort();
    ids.dedup();
    let shown: serde_json::Map<String, J> = ids.into_iter().filter_map(|k| Some((k.to_string(), nodes.get(k)?.clone()))).filter(|(_, n)| n["kind"] != "state" || n.to_string().len() < 400).collect();
    J::Object(shown).to_string().chars().take(16000).collect()
}

fn rejection(r: &Reject) -> String {
    format!("{}{}{}{}", r.op.map_or(String::new(), |i| format!("operation {i}: ")), r.message, r.at.as_ref().map_or(String::new(), |a| format!(" at {a}")), r.hint.as_ref().map_or(String::new(), |h| format!(" ({h})")))
}

/// Checks a builder's program on a copy of the world: it stays in its region, it applies, nothing faults,
/// and nothing in the region overlaps or runs out of the window at any of the audit's sizes.
pub fn check_region(w: &World, space: &str, r: &Region, ops: &[J]) -> Result<(), Vec<String>> {
    let nodes = w.space(space).map_err(|e| vec![e.message])?;
    let tag = r.tag();
    let mut problems = vec![];
    let mut made: Vec<&str> = vec![];
    for (i, o) in ops.iter().enumerate() {
        let id = o["id"].as_str().unwrap_or("");
        // a change to a member of a part made earlier in the program, such as what a menu does when a choice is made
        if o["op"] == "patch" && o["space"] == space && id.split_once('.').is_some_and(|(part, _)| made.contains(&part)) {
            continue;
        }
        if !matches!(o["op"].as_str(), Some("create" | "use")) || o["space"].as_str() != Some(space) {
            problems.push(format!("operation {i}: only create and use in the space '{space}'"));
            continue;
        }
        if !id.starts_with(&tag) {
            problems.push(format!("operation {i}: the id '{id}' must start with '{tag}'"));
        }
        if nodes.contains_key(id) || made.contains(&id) {
            problems.push(format!("operation {i}: '{id}' already exists"));
        }
        let holder = if o["op"] == "use" { o["fields"]["in"].as_str() } else { o["node"]["in"].as_str() };
        let free = o["op"] == "create" && matches!(o["node"]["kind"].as_str(), Some("state" | "worker"));
        match holder {
            Some(h) if h == r.id || made.contains(&h) => {}
            Some(h) => problems.push(format!("operation {i}: '{id}' is in '{h}', which is not '{}' or a group created before it in your program", r.id)),
            None if free => {}
            None => problems.push(format!("operation {i}: '{id}' needs \"in\": '{}' or one of your groups", r.id)),
        }
        made.push(id);
    }
    if !problems.is_empty() {
        problems.truncate(10);
        return Err(problems);
    }
    let next = match apply_batch(w, ops) {
        Ok((next, notes)) => {
            let mine: Vec<String> = notes.iter().filter(|n| n.at.rsplit('/').next().is_some_and(|e| e.starts_with(&tag))).map(|n| format!("fault at {}: {}", n.at, n.message)).take(6).collect();
            if !mine.is_empty() {
                return Err(mine);
            }
            next
        }
        Err(e) => return Err(vec![rejection(&e)]),
    };
    let built = as_built(&next, space, r.screen.as_deref());
    let Ok(nodes) = built.space(space) else { return Ok(()) };
    for (id, problem) in crate::behaviour::shut_inputs(nodes).into_iter().chain(crate::behaviour::loose_controls(nodes)).filter(|f| inside(nodes, &f.0, &r.id)) {
        problems.push(format!("'{id}': {problem}"));
    }
    for (tick, state, by) in stale_ticks(nodes).into_iter().filter(|t| t.0.starts_with(&tag)) {
        problems.push(format!("the tick on '{tick}' sets '{state}', which the action of '{by}' reads: {TICK_HINT}"));
    }
    let fills = medium_kernel::project(nodes, &built.library, 0.0).is_ok_and(|p| p.uses_window);
    let sizes: Vec<[f64; 2]> = if fills { WINDOW_SIZES.to_vec() } else { vec![[medium_render::FRAME.0, medium_render::FRAME.1]] };
    for size in sizes {
        let Ok(rep) = audit_one(&built, space, size) else { continue };
        for f in rep["found"].as_array().into_iter().flatten() {
            let ids: Vec<&str> = f["id"].as_str().into_iter().chain(f["ids"].as_array().into_iter().flatten().filter_map(J::as_str)).collect();
            if ids.iter().any(|i| !i.starts_with("ph_") && inside(nodes, i, &r.id)) {
                let line = format!("at a {}×{} window: {} {} {}", size[0], size[1], f["problem"].as_str().unwrap_or(""), ids.join(", "), f["hint"].as_str().unwrap_or(""));
                if !problems.iter().any(|p: &String| p.split_once(": ").map(|x| x.1) == line.split_once(": ").map(|x| x.1)) {
                    problems.push(line);
                }
            }
        }
        for f in rep["faults"].as_array().into_iter().flatten() {
            let at = f["at"].as_str().unwrap_or("");
            if at.split('/').next_back().is_some_and(|e| inside(nodes, e.split('.').next().unwrap_or(e), &r.id) && !e.starts_with("ph_")) && !f.to_string().contains(medium_kernel::CONTRACT) {
                problems.push(format!("fault: {f}"));
            }
        }
    }
    problems.truncate(10);
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

struct Job {
    region: Region,
    name: String,
    attempt: u8,
    stalls: u8,
    repair: String,
    /// The refused program a repair is a patch to; empty when the answer is a whole program.
    prev: Vec<J>,
    /// Entities already put in the world while the program was still being written (see `stream`); the
    /// checked program takes their place when it is committed.
    streamed: Vec<String>,
}

/// A builder at work: the job, each harness run started for it (a second is started when the first is
/// slow, and the first to answer wins), how far its log has been read, and when it began.
struct Work {
    job: Job,
    tries: Vec<(medium_store::scheduler::Agent, PathBuf)>,
    read: u64,
    /// The answer so far, how far the log has been read for it, how many of its operations were taken,
    /// the ones not yet in the world, and whether writing-as-it-goes is still on for this run.
    text: String,
    text_read: u64,
    taken: usize,
    pending: Vec<J>,
    live: bool,
    latest:&'static str,
    last_update:String,
}

/// What the build pass did.
#[derive(Default, Debug)]
pub struct Built {
    /// Every region that ended up a leaf, built or not.
    pub leaves: Vec<String>,
    pub built: usize,
    pub failed: Vec<String>,
    /// The regions left unbuilt after every repair, whole, so that they can be given to a builder again.
    pub left: Vec<Region>,
    pub splits: usize,
    pub repairs: usize,
    /// Builders started again after stalling.
    pub stalls: usize,
    pub agents: usize,
}

pub fn navigation(region:&Region)->bool{
    let role=region.role.to_ascii_lowercase();
    role.contains("nav") || role.contains("tab bar") || matches!(region.id.as_str(),"r_nav"|"r_tabs"|"r_sidebar")
}

// A small text overflow can be corrected locally. Only accept the edit if
// the complete layout passes the same checks at every supported size.
fn fit_short_labels(ops:&[J],errors:&[String])->Option<Vec<J>>{
    if errors.is_empty(){return None}
    let mut adjusted=ops.to_vec();
    let mut seen=std::collections::HashSet::new();
    for error in errors{
        let (_,reason)=error.split_once(" window: a short label is cut to an ellipsis: ")?;
        let (_,numbers)=reason.rsplit_once(" needs about ")?;
        let (wanted,rest)=numbers.split_once(" px and has ")?;
        let (room,rest)=rest.split_once(' ')?;
        let id=rest.split_whitespace().next()?;
        let (want,width)=(wanted.parse::<f64>().ok()?,room.parse::<f64>().ok()?);
        if !want.is_finite() || !width.is_finite() || width<=0. || want<=width || want>width*1.08{return None}
        if !seen.insert(id){continue}
        let node=&mut adjusted.iter_mut().find(|v|v["id"]==id)?["node"];
        if node["kind"]!="text"{return None}
        let size=node["size"].as_f64()?;
        let smaller=(size*width/want-0.25).floor().max(size-2.);
        if smaller<12. || smaller>=size{return None}
        node["size"]=json!(smaller);
    }
    Some(adjusted)
}

fn section(title:&str,id:&str)->String{
    let name=if title.trim().is_empty(){id.trim_start_matches("r_")}else{title};
    name.replace('_'," ").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(48).collect()
}

fn repair_label(reason:&str)->&'static str{
    if reason.contains("overlap"){"Separating overlapping items"}
    else if reason.contains("cut") || reason.contains("fit") || reason.contains("outside"){"Making the layout fit"}
    else if reason.contains("unknown") || reason.contains("reference"){"Checking connections"}
    else{"Correcting a failed check"}
}

fn publish(store:&medium_store::Store,ctx:&Ctx,job:&Job,state:&str,detail:&str){
    let r=&job.region;
    store.build_step(ctx.ask,&ctx.space,&r.id,&job.name,&section(&r.title,&r.id),state,detail);
}

// Map program shapes to fixed phrases. Never echo generated text, data or commands.
fn describe(op:&J)->&'static str{
    let node=if op["op"]=="use"{&op["fields"]}else{&op["node"]};
    if node.get("edit").is_some(){return "Adding an input field"}
    if node.get("press").is_some() || node.get("on").is_some(){return "Connecting a control"}
    if node.get("each").is_some(){return "Laying out rows"}
    if op["op"]=="use" && op["name"].as_str().is_some_and(|s|s.contains("chart")){return "Adding a chart"}
    match node["kind"].as_str(){
        Some("state")=>"Setting up data",
        Some("worker")=>"Setting up an assistant",
        Some("text")=>"Adding labels",
        Some("icon")=>"Adding icons",
        Some("image")=>"Placing images",
        Some("link"|"portal")=>"Connecting views",
        Some("path"|"line"|"dots")=>"Drawing graphics",
        _=>"Building the layout",
    }
}

#[test]
fn status_is_derived_from_actions(){
    assert_eq!(describe(&json!({"op":"use","name":"bar_chart"})),"Adding a chart");
    assert_eq!(describe(&json!({"node":{"kind":"text","text":"private"}})),"Adding labels");
    assert_eq!(describe(&json!({"node":{"kind":"text","edit":"secret"}})),"Adding an input field");
    assert_eq!(repair_label("two texts overlap"),"Separating overlapping items");
    assert_eq!(section("","r_customer_list"),"customer list");
}

fn progress(w:&Work)->String{
    let elapsed=w.tries[0].0.elapsed().as_secs();

    if w.job.attempt>0{return format!("{} · try {}",repair_label(&w.job.repair),w.job.attempt+1)}
    if w.job.stalls>0{return "Retrying after a timeout".into()}
    if !w.job.streamed.is_empty(){return format!("{} · {} shown",w.latest,w.job.streamed.len())}
    if w.taken>0{return format!("Checking {} draft changes",w.taken)}
    if !w.text.is_empty(){return "Receiving the first draft".into()}
    if elapsed>=20{"Working on the first draft".into()}else{"Preparing the layout".into()}
}

/// The build pass: one builder per region, each answering with its whole region as one program, at most
/// a bounded number at a time. A refused program goes back once with the exact problems; a split region becomes
/// parts with builders of their own, within MAX_DEPTH and BUDGET. Each region's content is committed the
/// moment it passes, so the person watches the regions fill in one by one.
pub fn build_pass(ctx: &Ctx, regions: Vec<Region>) -> Result<Built, Reject> {
    let feed=open()?;
    let mut out = Built::default();
    let mut queue: VecDeque<Job> = VecDeque::new();
    let mut started = 0usize;
    let mut waiting: Vec<String> = regions.iter().map(|r| r.id.clone()).collect();
    // regions whose content is arriving: their skeleton is put away as soon as there is something to see
    let mut showing: Vec<String> = vec![];
    for r in regions {
        started += 1;
        queue.push_back(Job { name: friendly(started - 1), region: r, attempt: 0, stalls: 0, repair: String::new(), prev: vec![], streamed: vec![] });
    }
    for job in &queue {publish(&feed,ctx,job,"queued","Coming up next");}
    let mut running: Vec<Work> = vec![];
    // logs are numbered on from those already there, so that a second pass keeps the first one's
    let first = (1..).take_while(|n| ctx.dir.join(format!("ask-{}-b{n}.log", ctx.ask)).exists()).count();
    let mut spawned = first;
    let mut beat = 0u32;
    let start = |job: &Job, spawned: &mut usize, started: usize| -> Option<(medium_store::scheduler::Agent, PathBuf)> {
        let can_split = job.region.depth < MAX_DEPTH && started + 2 <= BUDGET && job.attempt == 0;
        let prompt = region_prompt(&job.name, ctx, &job.region, can_split, &job.repair);
        *spawned += 1;
        let log = ctx.dir.join(format!("ask-{}-b{spawned}.log", ctx.ask));
        // a builder answers with a program and uses no tools, so it starts the quick way. It starts on the
        // smaller model: the engine's check, not the model's size, is what makes its program right. One the
        // check has refused twice, or that ran out of time twice, has shown the region is hard: it moves up
        let on = if job.attempt >= REPAIRS || job.stalls >= STALL_RETRIES { None } else { ctx.build_model.as_deref() }.or(ctx.think_model.as_deref());
        medium_store::extra::command_plain_on(&ctx.agent, &prompt, &log, on).and_then(|c|crate::scheduled(c,medium_store::scheduler::Kind::Build).ok()).map(|c| (c, log))
    };
    // The shared scheduler controls admission, including memory and CPU backoff.
    let limit=parallelism();
    loop {
        let mut active:usize=running.iter().map(|w|w.tries.len()).sum();
        while active < limit {
            let Some(job) = queue.pop_front() else { break };
            match start(&job, &mut spawned, started) {
                Some(run) => {
                    // a first, whole program shows as it is written; a repair is a patch and waits for its check
                    let live = job.prev.is_empty() && job.streamed.is_empty() && !std::env::var("MEDIUM_STREAM").is_ok_and(|v| v == "off");
                    if !run.0.elapsed().is_zero(){
                        publish(&feed,ctx,&job,"active",if job.attempt>0{repair_label(&job.repair)}else{"Starting this section"});
                    }
                    active+=1;
                    running.push(Work { job, tries: vec![run], read: 0, text: String::new(), text_read: 0, taken: 0, pending: vec![], live,latest:"Building the layout",last_update:String::new() })
                }
                None => {publish(&feed,ctx,&job,"failed","Could not start");out.failed.push(job.region.id.clone())},
            }
        }
        if running.is_empty() {
            break;
        }
        // what each builder is doing shows in its region's placeholder and in the activity stream
        let mut said = vec![];
        for w in running.iter_mut() {
            // an answer is a program, not something to read: only words a builder says along the way are shown
            said.extend(medium_store::extra::tail_steps(&w.tries[0].1, &mut w.read).into_iter().filter(|t| !crate::is_program(t)).map(|t| (w.job.name.clone(), w.job.region.id.clone(), t)));
        }
        if !said.is_empty() {
            let mut s = open()?;
            for (n, id, t) in &said {
                s.record(n, "says", &ctx.space, t);
                s.set_live(&ctx.space, &format!("ph_{id}_s"), &json!(t));
            }
        }
        // each operation goes into the world as soon as it is written, so the region fills in while its
        // builder is still writing; the whole program is checked, and takes its place, when it ends
        for w in running.iter_mut().filter(|w| w.live && (w.taken==0 || beat%4==0)) {
            let first = w.job.streamed.is_empty();
            stream(ctx, w);
            if first && !w.job.streamed.is_empty() {
                showing.push(w.job.region.id.clone());
                open()?.set_live(&ctx.space, "ph_waiting", &listed(&waiting, &showing));
            }
        }
        // No log text or model reasoning reaches the cursor. Sample each
        // worker at most once a second. The store coalesces identical states.
        for w in &mut running{
            if !w.tries[0].0.elapsed().is_zero() && (w.last_update.is_empty() || beat%5==0){
                let label=progress(w);
                if label!=w.last_update{
                    publish(&feed,ctx,&w.job,"active",&label);
                    w.last_update=label;
                }
            }
        }
        beat += 1;
        if beat % 3 == 0 && crate::stop_requested() {
            for mut w in running {
                w.tries.iter_mut().for_each(|t| t.0.stop());
                out.failed.push(w.job.region.id.clone());
            }
            out.failed.extend(queue.into_iter().map(|j| j.region.id));
            break;
        }
        let mut still = vec![];
        for mut w in running {
            // a harness run that has said nothing for a while has usually stalled for good, and nothing in its
            // log tells a stall from slow writing: a second run is started beside it, and the first to answer wins
            if active < limit && queue.is_empty() && w.tries.len() == 1 && w.tries[0].0.elapsed().as_secs() > if w.live { HEDGE_SECS } else { HEDGE_SECS + 30 } && w.text.is_empty() {
                if let Some(run) = start(&w.job, &mut spawned, started) {
                    out.stalls += 1;
                    active+=1;
                    w.tries.push(run);
                }
            }
            // done when its process ended, or the moment its answer is whole (the harness winds down after)
            let done = w.tries.iter_mut().position(|t| !matches!(t.0.try_wait(), Ok(None)) || medium_store::extra::answered(&t.1));
            // the second run gets time of its own before both are given up
            let late = w.tries[0].0.elapsed().as_secs() > BUILDER_SECS && w.tries.last().is_some_and(|t| t.0.elapsed().as_secs() > BUILDER_SECS / 2);
            if done.is_none() && !late {
                still.push(w);
                continue;
            }
            let answer = done.and_then(|i| medium_store::extra::answer_text(&w.tries[i].1));
            w.tries.iter_mut().for_each(|t| t.0.stop());
            // a run that was still writing when its time ran out had not stalled: its program is too long, and
            // the same request would run out again
            let writing = w.text.len() > 400;
            let job = w.job;
            if done.is_none() {
                open()?.record(&job.name, "refused", &ctx.space, &format!("{} took longer than {BUILDER_SECS} s and was stopped", job.region.id));
                if job.stalls < STALL_RETRIES {
                    let repair = if writing { "\n\n(Your previous attempt was still writing when its time ran out and was stopped. Answer with a compact program of at most 40 operations: the essential interface and behaviour, repeated rows with each, no decoration.)".to_string() } else { job.repair.clone() };
                    publish(&feed,ctx,&job,"retry","Timed out · retry queued");
                    queue.push_back(Job { stalls: job.stalls + 1, repair, ..job });
                    continue;
                }
            }
            match settle(ctx, &job, answer, done.is_none(), &mut started)? {
                Outcome::Built => {
                    publish(&feed,ctx,&job,"done","Section ready");
                    out.built += 1;
                    out.leaves.push(job.region.id.clone());
                    waiting.retain(|x| *x != job.region.id);
                    open()?.set_live(&ctx.space, "ph_waiting", &listed(&waiting, &showing));
                }
                Outcome::Split(parts) => {
                    publish(&feed,ctx,&job,"split","Divided into smaller sections");
                    out.splits += 1;
                    waiting.retain(|x| *x != job.region.id);
                    waiting.extend(parts.iter().map(|p| p.id.clone()));
                    open()?.set_live(&ctx.space, "ph_waiting", &listed(&waiting, &showing));
                    for p in parts {
                        queue.push_back(Job { name: friendly(started), region: p, attempt: 0, stalls: 0, repair: String::new(), prev: vec![], streamed: vec![] });
                        publish(&feed,ctx,queue.back().unwrap(),"queued","Coming up next");
                        started += 1;
                    }
                }
                Outcome::Again(why, prev) if job.attempt < REPAIRS => {
                    out.repairs += 1;
                    open()?.record(&job.name, "refused", &ctx.space, &format!("{} needs a fix: {}", job.region.id, first_problem(&why)));
                    publish(&feed,ctx,&job,"retry",repair_label(&why));
                    let first=job.attempt==0 && navigation(&job.region);
                    let retry=Job { attempt: job.attempt + 1, repair: why, prev, ..job };
                    if first {queue.push_front(retry)} else {queue.push_back(retry)}
                }
                Outcome::Again(why, _) => {
                    open()?.record(&job.name, "refused", &ctx.space, &format!("{} left unbuilt: {}", job.region.id, first_problem(&why)));
                    out.failed.push(job.region.id.clone());
                    out.leaves.push(job.region.id.clone());
                    publish(&feed,ctx,&job,"failed","Needs another pass");
                    out.left.push(job.region.clone());
                }
            }
        }
        running = still;
        if !running.is_empty() { std::thread::sleep(std::time::Duration::from_millis(200)); }
    }
    out.agents = spawned - first;
    Ok(out)
}

/// The `waiting` list the placeholders read: regions not built yet, less those whose content is arriving.
fn listed(waiting: &[String], showing: &[String]) -> J {
    J::Array(std::iter::once(json!("list")).chain(waiting.iter().filter(|x| !showing.contains(x)).map(|x| json!(x))).collect())
}

/// The whole operations of a program that is still being written: each element of its array that has
/// closed. The second value is false when the answer is not a program (a split) or an element does not read.
pub fn ops_so_far(text: &str) -> (Vec<J>, bool) {
    let Some(at) = text.find(['[', '{']) else { return (vec![], true) };
    if !text[at..].starts_with('[') {
        return (vec![], false);
    }
    let (mut out, mut depth, mut in_text, mut escaped, mut from) = (vec![], 0usize, false, false, 0usize);
    for (i, b) in text.bytes().enumerate().skip(at) {
        if in_text {
            match (escaped, b) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_text = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_text = true,
            b'{' | b'[' => {
                depth += 1;
                if depth == 2 {
                    from = i;
                }
            }
            b'}' | b']' => {
                if depth == 0 {
                    return (out, false);
                }
                depth -= 1;
                if depth == 1 {
                    match serde_json::from_str::<J>(&text[from..=i]) {
                        Ok(o) if o.is_object() => out.push(o),
                        _ => return (out, false),
                    }
                }
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
    }
    (out, true)
}

/// Puts what a builder has written so far into the world. Only operations that are plainly its own (its
/// ids, inside its region) and that apply without a fault are committed; anything else waits for more of the
/// program, or for the check at the end. Whatever goes in is noted in `job.streamed`, so the checked
/// program can take its place.
fn stream(ctx: &Ctx, w: &mut Work) {
    let before=w.text.len();
    medium_store::extra::partial_text(&w.tries[0].1, &mut w.text_read, &mut w.text);
    if before==w.text.len(){return}
    let (ops, reads) = ops_so_far(&w.text);
    if ops.len() <= w.taken {
        w.live = w.live && reads;
        return;
    }
    let r = &w.job.region;
    let tag = r.tag();
    let mut fresh = whole_ops(ops[w.taken..].to_vec(), &ctx.space);
    w.taken = ops.len();
    drop_unknown_fields(&mut fresh);
    for o in fresh {
        let id = o["id"].as_str().unwrap_or("");
        let holder = if o["op"] == "use" { o["fields"]["in"].as_str() } else { o["node"]["in"].as_str() };
        let free = o["op"] == "create" && matches!(o["node"]["kind"].as_str(), Some("state" | "worker"));
        let made = |h: &str| w.job.streamed.iter().any(|x| x == h) || w.pending.iter().any(|p| p["id"] == h);
        let own = matches!(o["op"].as_str(), Some("create" | "use")) && id.starts_with(&tag) && !made(id) && match holder {
            Some(h) => h == r.id || made(h),
            None => free,
        };
        if !own {
            // not something to show early: the check at the end will say what is wrong with it
            w.live = false;
            break;
        }
        w.pending.push(o);
    }
    w.live = w.live && reads;
    if w.pending.is_empty() {
        return;
    }
    let Ok(mut store) = open() else { return };
    let Ok((rev, world)) = store.read() else { return };
    // an operation may read a state written a little later in the program: then it waits for it
    if !apply_batch(&world, &w.pending).is_ok_and(|(_, notes)| notes.is_empty()) {
        return;
    }
    if store.commit(&json!({"base": rev, "author": w.job.name, "ops": w.pending})).is_ok() {
        if let Some(op)=w.pending.last(){w.latest=describe(op);}
        w.job.streamed.extend(w.pending.drain(..).filter_map(|o| o["id"].as_str().map(str::to_string)));
    }
}

/// The operations that take out what `stream` put in, newest first.
fn unstream(space: &str, streamed: &[String]) -> Vec<J> {
    streamed.iter().rev().map(|id| json!({"op": "delete", "space": space, "id": id, "tree": true})).collect()
}

/// The first problem in a message written for a builder, as one line for the activity stream.
fn first_problem(why: &str) -> String {
    why.lines().find_map(|l| l.strip_prefix("- ")).unwrap_or(why.trim()).chars().take(120).collect()
}

enum Outcome {
    Built,
    Split(Vec<Region>),
    /// Refused, with what to tell the builder and the program its next answer patches (empty: a whole program).
    Again(String, Vec<J>),
}

/// A builder's answer, read from plain text: a JSON array of operations (a program, or a patch to one), or a
/// JSON object asking to split. Code fences and words around the JSON are ignored.
/// What can be kept of a program whose JSON does not read as a whole: its operations one at a time. Each
/// is cut at the next `{"id"` and read on its own (with the one-bracket repair); the ones that still do not
/// read are named, so only they are asked for again instead of the whole program.
pub fn salvage(text: &str) -> Option<(Vec<J>, Vec<String>)> {
    let body = text[text.find('[')?..].replace(['\n', '\r'], " ");
    // where each operation starts: `{"id"` outside any string
    let (mut starts, mut in_text, mut escaped) = (vec![], false, false);
    let bytes = body.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if in_text {
            match (escaped, b) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_text = false,
                _ => {}
            }
        } else if b == b'"' {
            in_text = true;
        } else if b == b'{' && body[i + 1..].trim_start().starts_with("\"id\"") {
            // an operation, not an object inside one: it follows the opening bracket or a comma at the top
            let before = body[..i].trim_end();
            if before.ends_with('[') && before.len() == 1 || before.ends_with("},") || before.ends_with("} ,") {
                starts.push(i);
            }
        }
    }
    if starts.len() < 2 {
        return None;
    }
    let (mut good, mut bad) = (vec![], vec![]);
    for (k, &at) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(body.len());
        let piece = body[at..end].trim().trim_end_matches(']').trim().trim_end_matches(',').trim();
        match ops_in(&format!("[{piece}]")).filter(|a| a.len() == 1 && a[0]["id"].is_string()) {
            Some(mut a) => good.push(a.remove(0)),
            None => {
                let id: String = piece.split("\"id\"").nth(1).and_then(|t| t.split('"').nth(1)).unwrap_or("").to_string();
                if !id.is_empty() {
                    // its place is held, so what goes inside it still has somewhere to go
                    good.push(json!({"id": id, "kind": "group"}));
                    bad.push(id);
                }
            }
        }
    }
    (good.len() > bad.len()).then_some((good, bad))
}

fn read_answer(text: &str) -> Option<J> {
    let at = text.find(['[', '{'])?;
    let body = text[at..].replace(['\n', '\r'], " ");
    if body.starts_with('[') {
        return ops_in(&body).map(|ops| json!({"kind": "build", "ops": ops}));
    }
    let first: J = serde_json::Deserializer::from_str(&body).into_iter::<J>().next()?.ok()?;
    match first.get("ops") {
        Some(J::Array(_)) => Some(json!({"kind": "build", "ops": first["ops"]})),
        _ if first["kind"] == "split" || first.get("parts").is_some() => Some(json!({"kind": "split", "split_layout": first["split_layout"], "parts": first["parts"]})),
        // a single operation on its own
        _ if first.get("id").is_some() => Some(json!({"kind": "build", "ops": [first]})),
        _ => None,
    }
}

/// Operations as builders write them, short, made whole: the space is this one; an operation with a part's
/// `name` is a use and any other a create, whose fields may sit beside its id instead of inside "node".
pub fn whole_ops(ops: Vec<J>, space: &str) -> Vec<J> {
    ops.into_iter().map(|o| {
        let J::Object(mut m) = o else { return o };
        if m.get("remove") == Some(&json!(true)) {
            return J::Object(m);
        }
        m.insert("space".into(), json!(space));
        if !m.contains_key("op") {
            m.insert("op".into(), json!(if m.contains_key("name") && !m.contains_key("node") && !m.contains_key("kind") { "use" } else { "create" }));
        }
        if m["op"] == "create" && !m.contains_key("node") {
            let node: serde_json::Map<String, J> = m.iter().filter(|(k, _)| !matches!(k.as_str(), "op" | "space" | "id")).map(|(k, v)| (k.clone(), v.clone())).collect();
            m.retain(|k, _| matches!(k.as_str(), "op" | "space" | "id"));
            m.insert("node".into(), J::Object(node));
        }
        J::Object(m)
    }).collect()
}

/// A program as shown back to its builder: each operation in the short form it is written in.
fn short_ops(ops: &[J]) -> String {
    let short: Vec<J> = ops.iter().map(|o| {
        let mut m = serde_json::Map::new();
        m.insert("id".into(), o["id"].clone());
        match (o["op"].as_str(), o["node"].as_object()) {
            (Some("create"), Some(node)) => m.extend(node.iter().map(|(k, v)| (k.clone(), v.clone()))),
            _ => m.extend(o.as_object().into_iter().flatten().filter(|(k, v)| !matches!(k.as_str(), "space" | "id") && !(*k == "op" && *v == "use")).map(|(k, v)| (k.clone(), v.clone()))),
        }
        J::Object(m)
    }).collect();
    serde_json::to_string(&short).unwrap_or_default()
}

/// A patch merged into the program it repairs: an operation with a known id replaces that one where it
/// stands, `{"id": ID, "remove": true}` takes one out, and a new id is added at the end.
fn patched(mut prev: Vec<J>, patch: Vec<J>) -> Vec<J> {
    for o in patch {
        let at = prev.iter().position(|p| p["id"] == o["id"]);
        match (at, o["remove"] == true) {
            (Some(i), true) => { prev.remove(i); }
            (Some(i), false) => prev[i] = o,
            (None, true) => {}
            (None, false) => prev.push(o),
        }
    }
    prev
}

/// Reads a finished builder's answer and does what it says, if the engine accepts it.
fn settle(ctx: &Ctx, job: &Job, answer: Option<String>, timed_out: bool, started: &mut usize) -> Result<Outcome, Reject> {
    let space = &ctx.space;
    let r = &job.region;
    let keep = || job.prev.clone();
    if timed_out {
        return Ok(Outcome::Again("\n\n(Your previous attempts stalled and were stopped. Answer quickly with a compact program of at most 30 operations: the essential interface and behaviour first.)".into(), vec![]));
    }
    let mut unread: Vec<String> = vec![];
    let a = match answer.as_deref().and_then(read_answer) {
        Some(a) => a,
        // a program with a misplaced bracket: keep every operation that reads, ask again only for the rest
        None => match answer.as_deref().and_then(salvage) {
            Some((good, bad)) if bad.is_empty() => json!({"kind": "build", "ops": good}),
            Some((good, bad)) if job.prev.is_empty() => {
                unread = bad;
                json!({"kind": "build", "ops": good})
            }
            _ => return Ok(Outcome::Again("\n\n(Your previous attempt gave no JSON array of operations. Answer with only that array now.)".into(), vec![])),
        },
    };
    if !unread.is_empty() {
        let kept = whole_ops(a["ops"].as_array().cloned().unwrap_or_default(), space);
        return Ok(Outcome::Again(format!("\n\n(Your program was kept, except these operations, whose JSON could not be read because a bracket is misplaced in each: {}. Answer with ONLY those operations, corrected, as a JSON array; count the brackets of nested expressions.)", unread.join(", ")), kept));
    }
    if a["kind"] == "split" {
        let parts: Vec<&J> = a["parts"].as_array().into_iter().flatten().take(4).collect();
        let can = r.depth < MAX_DEPTH && *started + parts.len() <= BUDGET && job.attempt == 0;
        if !job.streamed.is_empty() {
            // a second run answered with a split after the first had begun to show a program
            let mut store = open()?;
            let rev = store.head()?;
            let _ = store.commit(&json!({"base": rev, "author": job.name, "ops": unstream(space, &job.streamed)}));
        }
        if !can || parts.len() < 2 {
            return Ok(Outcome::Again("\n\n(Your previous answer split the region, which is not possible here. Build the whole region as one program: a JSON array of operations.)".into(), vec![]));
        }
        return split(ctx, r, a["split_layout"].as_str().unwrap_or("column"), &parts).map(Outcome::Split);
    }
    let answered = whole_ops(a["ops"].as_array().cloned().unwrap_or_default(), space);
    if answered.is_empty() {
        return Ok(Outcome::Again("\n\n(Your previous answer held no operations. Answer with a JSON array of operations.)".into(), keep()));
    }
    // a repair is a patch to the refused program; anything else is the whole program
    let mut ops = if job.prev.is_empty() { answered } else { patched(job.prev.clone(), answered) };
    let dropped = drop_unknown_fields(&mut ops);
    let mut store = open()?;
    let (rev, w) = store.read()?;
    if let Ok(nodes) = w.space(space) {
        crate::mend::settle(&mut ops, &w.library, nodes);
    }
    let known = states_note(&w, space);
    let again = |mut problems: Vec<String>, ops: Vec<J>| {
        let shown: String = short_ops(&ops).chars().take(16000).collect();
        // a program that names something that is not there was guessing a neighbour's id: it is shown the real ones
        if problems.iter().any(|p| p.contains("does not exist")) && !known.is_empty() {
            problems.push(known.trim().to_string());
        }
        Outcome::Again(format!("\n\nYour program, below, was refused by the engine:\n- {}\nAnswer with ONLY the operations that must change, as a JSON array: an operation whose id is already in your program replaces that operation; {{\"id\": ID, \"remove\": true}} takes one out; an operation with a new id is added at the end. Do not repeat operations that stay as they are: the engine merges your answer into the program.\n\nYour program:\n{shown}", problems.join("\n- ")), ops)
    };
    // what was shown while the program was being written comes out as the checked program goes in
    let clear = unstream(space, &job.streamed);
    let w = match apply_batch(&w, &clear) {
        Ok((cleared, _)) if !clear.is_empty() => cleared,
        _ => w,
    };
    let mut checked = check_region(&w, space, r, &ops);
    // a record looked up that is not there shows as a blank: no call to a model is needed to say so
    if checked.as_ref().is_err_and(|p| crate::mend::missing_record(p)) {
        let blank = crate::mend::blanks(&ops);
        let again = check_region(&w, space, r, &blank);
        if again.as_ref().err().is_none_or(|p| !crate::mend::missing_record(p)) {
            ops = blank;
            checked = again;
        }
    }
    if let Err(problems) = checked {
        // something sliced by its box is worth a repair, but not worth leaving the region empty: after the
        // last repair such a program is kept, and the critic is told about it by the same check
        let only_cut = problems.iter().all(|p| p.contains("cut off at the"));
        if let Some(fitted)=fit_short_labels(&ops,&problems).filter(|v|check_region(&w,space,r,v).is_ok()){
            ops=fitted;
        }else if !(only_cut && job.attempt >= REPAIRS) {
            return Ok(again(problems, ops));
        }
    }
    let whole: Vec<J> = clear.iter().chain(ops.iter()).cloned().collect();
    match store.commit(&json!({"base": rev, "author": job.name, "ops": whole})) {
        Ok(_) => {
            store.record(&job.name, "says", space, &format!("built {} in one program of {} operations{}", r.id, ops.len(), if dropped.is_empty() { String::new() } else { format!(" (dropped unknown fields: {})", dropped.join(", ")) }));
            Ok(Outcome::Built)
        }
        Err(e) => Ok(again(vec![format!("refused when committed: {}", rejection(&e))], ops)),
    }
}

/// Divides a region into parts: groups inside it, each with a placeholder, pinned to its measured size.
fn split(ctx: &Ctx, r: &Region, layout: &str, parts: &[&J]) -> Result<Vec<Region>, Reject> {
    let space = &ctx.space;
    let layout = if matches!(layout, "row" | "grid") { layout } else { "column" };
    let mut store = open()?;
    let (rev, w) = store.read()?;
    let nodes = w.space(space)?;
    let mut ops = vec![
        json!({"op": "patch", "space": space, "id": r.id, "fields": {"layout": layout, "gap": 10, "scroll": false, "cols": if layout == "grid" { json!(2) } else { json!(null) }}}),
    ];
    if nodes.contains_key(&format!("ph_{}", r.id)) {
        ops.push(json!({"op": "delete", "space": space, "id": format!("ph_{}", r.id), "tree": true}));
    }
    let mut made: Vec<Region> = vec![];
    for p in parts {
        let mut id = format!("{}_{}", r.id, ident(p["name"].as_str().unwrap_or("part")));
        while nodes.contains_key(&id) || made.iter().any(|m| m.id == id) {
            id.push('2');
        }
        let strip = p["strip"].as_bool().unwrap_or(false);
        let mut node = json!({"kind": "group", "in": r.id, "layout": if strip { "row" } else { "column" }, "gap": 8});
        let fixed = p["fixed"].as_f64().unwrap_or(0.0).clamp(0.0, 600.0);
        if fixed >= 24.0 && layout != "grid" {
            node[if layout == "row" { "w" } else { "h" }] = json!(fixed);
        } else {
            node["grow"] = json!(p["grow"].as_f64().unwrap_or(1.0).clamp(1.0, 4.0));
        }
        if strip {
            node["align"] = json!("center");
        } else {
            node["scroll"] = if p["newest_last"] == true { json!("end") } else { json!(true) };
        }
        ops.push(json!({"op": "create", "space": space, "id": id, "node": node}));
        let title = p["title"].as_str().unwrap_or("").to_string();
        let brief = p["brief"].as_str().unwrap_or("").to_string();
        ops.extend(placeholder_ops(space, &id, &title, &brief, strip));
        made.push(Region { id, title, role: r.role.clone(), brief, strip, screen: r.screen.clone(), size: [0.0, 0.0], slope: [0.0, 0.0], depth: r.depth + 1, uses: r.uses.clone() });
    }
    // the `cols` set to null above is only meaningful for grids; drop it otherwise
    if layout != "grid" {
        if let Some(f) = ops[0]["fields"].as_object_mut() {
            f.remove("cols");
        }
    }
    store.commit(&json!({"base": rev, "author": "planner", "ops": ops}))?;
    // exact boxes for the parts, as for the planner's regions
    let (rev, w) = store.read()?;
    let built = as_built(&w, space, None);
    let ids: Vec<String> = made.iter().map(|m| m.id.clone()).collect();
    let sizes = measure(&built, space, r.screen.as_deref(), &ids);
    let mut pins = vec![];
    for m in made.iter_mut() {
        if let Some((a, k)) = sizes.get(&m.id) {
            m.size = *a;
            m.slope = *k;
            pins.push(json!({"op": "patch", "space": space, "id": m.id, "fields": {"w": pinned(a[0], k[0], "w"), "h": pinned(a[1], k[1], "h")}}));
        }
    }
    if !pins.is_empty() {
        store.commit(&json!({"base": rev, "author": "planner", "ops": pins})).ok();
    }
    store.record("planner", "says", space, &format!("{} splits into {}", r.id, made.iter().map(|m| m.id.as_str()).collect::<Vec<_>>().join(", ")));
    Ok(made)
}

/// What the closing audits find: layout at every size and screen, faults, controls that do not work,
/// regions nobody built, shared lists still empty, workers nothing runs. (count, report)
pub fn problems(w: &World, space: &str, leaves: &[String], data: &[J], workers: &[J]) -> (usize, J) {
    let report = audit(w, space).unwrap_or_else(|_| json!({}));
    let faults: Vec<J> = report["faults"].as_array().cloned().unwrap_or_default().into_iter().filter(|f| !f["message"].as_str().unwrap_or("").starts_with(medium_kernel::CONTRACT)).collect();
    let nodes = w.space(space).ok();
    let unfilled: Vec<String> = data.iter().filter_map(|d| {
        let id = d["id"].as_str()?;
        let now = nodes?.get(id)?.get("value")?.clone();
        (now == empty_for(&d["shape"]) && matches!(d["shape"][0].as_str(), Some("list"))).then(|| id.to_string())
    }).collect();
    let empty_regions: Vec<String> = nodes.map(|n| leaves.iter().filter(|id| !n.iter().any(|(k, x)| x["in"] == id.as_str() && !k.starts_with("ph_"))).cloned().collect()).unwrap_or_default();
    let behaviour = behaviour::audit(w, space).unwrap_or_else(|_| json!({"problems": 0}));
    let idle: Vec<String> = workers.iter().filter_map(|wk| wk["id"].as_str()).filter(|id| !nodes.is_some_and(|n| n.values().any(|x| x.to_string().contains(&format!("[\"run\",\"{id}\""))))).map(str::to_string).collect();
    let layout = report["problems"].as_u64().unwrap_or(0) as usize;
    let dead = behaviour["problems"].as_u64().unwrap_or(0) as usize;
    let stale: Vec<String> = nodes.map(|n| stale_ticks(n).into_iter().map(|(tick, state, by)| format!("the tick on '{tick}' sets '{state}', which the action of '{by}' reads: {TICK_HINT}")).collect()).unwrap_or_default();
    let count = faults.len() + layout + unfilled.len() + empty_regions.len() + idle.len() + dead + stale.len();
    (count, json!({
        "stale_ticks": stale,
        "layout_problems": layout, "layout": report["found"], "faults": faults,
        "controls_not_working": dead, "controls": behaviour["controls"],
        "behaviour": {"broken": behaviour["broken"], "unseen": behaviour["unseen"], "dead_inputs": behaviour["dead_inputs"], "roles": behaviour["roles"], "unreachable_screens": behaviour["unreachable_screens"]},
        "empty_regions": empty_regions, "empty_data": unfilled, "idle_workers": idle,
    }))
}

/// Layout problems in a 1280 × 800 window, over every screen: what a finisher's additions must not add to.
fn large_problems(w: &World, space: &str) -> usize {
    let screens: Vec<Option<String>> = match w.space(space).ok().and_then(|n| n.get("screen")).and_then(|s| s["shape"].as_array()) {
        Some(a) if a.first().is_some_and(|k| k == "one") => a.iter().skip(1).filter_map(|v| v.as_str()).map(|v| Some(v.to_string())).collect(),
        _ => vec![None],
    };
    screens.iter().map(|s| audit_one(&as_built(w, space, s.as_deref()), space, [1280.0, 800.0]).map_or(0, |r| r["problems"].as_u64().unwrap_or(0) as usize)).sum()
}

/// Fixes as a critic or a finisher writes them, made whole: an operation that names an entity already there
/// and says no op is a patch of the fields given; only operations in this space that make, change or remove.
fn as_fixes(ops: Vec<J>, space: &str, now: &World) -> Vec<J> {
    let there = now.space(space).ok();
    let ops: Vec<J> = ops.into_iter().map(|o| {
        let exists = o["id"].as_str().is_some_and(|id| there.is_some_and(|n| n.contains_key(id)));
        match o.as_object() {
            Some(m) if exists && !m.contains_key("op") && m.get("remove") != Some(&json!(true)) => {
                let beside = || m.iter().filter(|(k, _)| !matches!(k.as_str(), "id" | "space")).map(|(k, v)| (k.clone(), v.clone())).collect();
                let fields: serde_json::Map<String, J> = m.get("fields").and_then(J::as_object).cloned().unwrap_or_else(beside);
                json!({"op": "patch", "space": space, "id": o["id"], "fields": fields})
            }
            _ => o,
        }
    }).collect();
    let mut ops = whole_ops(ops, space);
    drop_unknown_fields(&mut ops);
    ops.into_iter().filter(|o| o["remove"] == true || (o["space"] == space && matches!(o["op"].as_str(), Some("create" | "use" | "patch" | "move" | "delete")))).collect()
}

/// What the finishers did.
#[derive(Default, Debug)]
pub struct Added {
    pub agents: usize,
    pub operations: usize,
    /// The needs (by number) a finisher's program was accepted for, and those still left.
    pub met: Vec<i64>,
    pub left: Vec<i64>,
}

/// The finishing pass: the needs the critic found unmet go to builders, one per part of the application, all
/// at once. Each answers with the operations that add what is missing to its part; the engine keeps a
/// program only if it leaves no more problems than there were, and a refused one goes back once.
pub fn add_pass(ctx: &Ctx, wanted: &[(String, Vec<(i64, String)>)], leaves: &[String], data: &[J], workers: &[J]) -> Result<Added, Reject> {
    let space = &ctx.space;
    let mut out = Added::default();
    // a part to finish: what to tell its builder, and the refused program its next answer is a patch to
    let mut todo: Vec<(usize, String, Vec<J>)> = (0..wanted.len().min(MAX_GROUPS)).map(|i| (i, String::new(), vec![])).collect();
    out.left.extend(wanted.iter().skip(MAX_GROUPS).flat_map(|w| w.1.iter().map(|n| n.0)));
    for round in 0..2 {
        if todo.is_empty() || crate::stop_requested() {
            break;
        }
        let mut next = vec![];
        for batch in todo.chunks(parallelism()) {
        if crate::stop_requested(){ next.extend_from_slice(batch); continue }
        let (_, w) = open()?.read()?;
        let nodes = w.space(space)?;
        let states = states_note(&w, space);
        let mut runs = vec![];
        for (i, note, prev) in batch {
            let (group, needs) = &wanted[*i];
            let there: Vec<J> = nodes.iter().filter(|(k, _)| inside(nodes, k, group)).map(|(k, n)| {
                let mut m = n.as_object().cloned().unwrap_or_default();
                m.insert("id".into(), json!(k));
                J::Object(m)
            }).collect();
            let shown: String = serde_json::to_string(&there).unwrap_or_default().chars().take(24000).collect();
            let list = needs.iter().map(|(_, n)| format!("- {n}")).collect::<Vec<_>>().join("\n");
            let tag = group.strip_prefix("r_").unwrap_or(group);
            let prompt = format!("{vocabulary}\n\n{context}\n\nYou are finishing the application '{space}', built by several agents for this request: {text}\n\nA check against the request found that the part '{group}' does not yet deliver these needs:\n{list}\n\nA need is met only when it works from the interface: the data has the field, something shows it, and a control changes it. Add exactly what is missing inside '{group}' (every new entity sits in it or in a group inside it), with new ids that start with '{tag}_x', reusing the shared data and the states that exist. Keep what works; make room by patching sizes or gaps rather than deleting, and keep everything inside the part's box.\n\nThe part as it stands (its stored entities):\n{shown}\n{states}\n\nAnswer with ONLY a JSON array of operations and nothing else: no words, no code fence. A new entity or part is written as described below; an operation whose id is already there and has no \"op\" is a patch of the fields it gives; {{\"op\": \"delete\", \"id\": ID}} removes one.{note}",
                text = ctx.text, context = with_data(ctx, None), vocabulary = ctx.vocabulary);
            let log = ctx.dir.join(format!("ask-{}-add{}-{}.log", ctx.ask, round + 1, i + 1));
            // the first try on the builders' model, the second on the planner's
            let on = if round == 0 { ctx.build_model.as_deref() } else { None }.or(ctx.think_model.as_deref());
            match medium_store::extra::command_plain_on(&ctx.agent, &prompt, &log, on).and_then(|c|crate::scheduled(c,medium_store::scheduler::Kind::Build).ok()) {
                Some(c) => {
                    out.agents += 1;
                    runs.push((*i, c, log, prev));
                }
                None => out.left.extend(needs.iter().map(|n| n.0)),
            }
        }
        open()?.record("critic", "says", space, &format!("{} builders are adding what the request asked for and is not there yet", runs.len()));
        // Show only sections whose finisher has actually started.
        let feed=open()?;
        let mut announced=std::collections::HashSet::new();
        // Poll every sibling, including those queued behind another request.
        while !crate::stop_requested(){
            let mut waiting=false;
            for (index,child,log,_) in &mut runs {
                if matches!(child.try_wait(),Ok(None)){
                    if !child.elapsed().is_zero() && announced.insert(*index){
                        let id=&wanted[*index].0;
                        let title=section("",id);
                        feed.build_step(ctx.ask,space,id,&format!("helper{}",*index+1),&title,"active","Finishing the controls");
                        feed.build_step(ctx.ask,space,"phase","finisher","Completing your app","active",&format!("Finishing {title}"));
                    }
                    if medium_store::extra::answered(log) || child.elapsed().as_secs()>FINISHER_SECS {
                        child.stop();
                    } else {waiting=true;continue}
                }
                if announced.remove(index){
                    let group=&wanted[*index].0;
                    feed.build_step(ctx.ask,space,group,&format!("helper{}",*index+1),&section("",group),"done","Checking the changes");
                }
            }
            if !waiting {break}
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        for (i, mut child, log, prev) in runs {
            let answer = medium_store::extra::answer_text(&log);
            child.stop();
            let (group, needs) = &wanted[i];
            feed.build_step(ctx.ask,space,group,&format!("helper{}",i+1),&section("",group),"done","Section ready");
            let mut store = open()?;
            let (rev, w) = store.read()?;
            let raw = answer.as_deref().and_then(read_answer).map(|a| a["ops"].as_array().cloned().unwrap_or_default()).or_else(|| answer.as_deref().and_then(salvage).map(|s| s.0)).unwrap_or_default();
            let mut ops = as_fixes(raw, space, &w);
            if !prev.is_empty() && !ops.is_empty() {
                ops = patched(prev.clone(), ops);
            }
            ops.retain(|o| o["remove"] != true);
            if let Ok(nodes) = w.space(space) {
                crate::mend::settle(&mut ops, &w.library, nodes);
            }
            if ops.is_empty() {
                next.push((i, "\n\n(Your previous answer held no operations that could be read. Answer with only the JSON array now, compact.)".to_string(), vec![]));
                continue;
            }
            let before = problems(&w, space, leaves, data, workers).0 + large_problems(&w, space);
            let shown: String = short_ops(&ops).chars().take(12000).collect();
            let faulty = |ops: &[J]| apply_batch(&w, ops).map_or_else(|e| vec![e.message], |(_, f)| f.into_iter().map(|f| f.message).collect());
            let ops = if crate::mend::missing_record(&faulty(&ops)) { crate::mend::blanks(&ops) } else { ops };
            let tried = apply_batch(&w, &ops).map(|(n, _)| {
                let (count, report) = problems(&n, space, leaves, data, workers);
                (count + large_problems(&n, space), report)
            });
            let why = match tried {
                Ok((after, _)) if after <= before => match store.commit(&json!({"base": rev, "author": "finisher", "ops": ops})) {
                    Ok(_) => {
                        out.operations += ops.len();
                        out.met.extend(needs.iter().map(|n| n.0));
                        store.record("finisher", "says", space, &format!("added to {group}: {}", needs.iter().map(|n| n.1.as_str()).collect::<Vec<_>>().join("; ").chars().take(200).collect::<String>()));
                        continue;
                    }
                    Err(e) => rejection(&e),
                },
                Ok((after, report)) => format!("it would leave {after} layout problems where there were {before} (counted at a 900 × 540 window, where your additions must be hidden or fit, and at 1280 × 800): {}", json!({"layout": report["layout"], "faults": report["faults"], "behaviour": report["behaviour"]}).to_string().chars().take(1800).collect::<String>()),
                Err(e) => rejection(&e),
            };
            store.record("finisher", "refused", space, &format!("{group}: {}", first_problem(&why)));
            next.push((i, format!("\n\nYour previous program, below, was refused by the engine: {why}\nAnswer with ONLY the operations that must change, as a JSON array: an operation whose id is already in your program replaces that operation, {{\"id\": ID, \"remove\": true}} takes one out of it, and a new id is added at the end. The engine merges your answer into the program.\n\nYour program:\n{shown}"), ops));
        }
        }
        todo = next;
    }
    out.left.extend(todo.iter().flat_map(|(i, _, _)| wanted[*i].1.iter().map(|n| n.0)));
    Ok(out)
}

/// What the critic did.
#[derive(Default, Debug)]
pub struct Critique {
    pub rounds: usize,
    pub applied: usize,
    pub refused: usize,
    pub before: usize,
    pub after: usize,
    pub verdicts: Vec<String>,
    /// The needs of the request (by number, from 1) the critic still found unmet after its last round.
    pub missing: Vec<i64>,
    /// Where the critic judged the application short of finished, and what belongs there: (region, what).
    pub improve: Vec<(String, String)>,
}

/// The polish pass: a critic sees the application as a person would (a picture at 1280 × 800) with the
/// audits, and answers with fixes as operations. The engine applies them only if they leave fewer problems,
/// or as many with the critic's visual changes. It stops when both audits are clean and the critic has
/// nothing more, or after CRITIC_ROUNDS.
pub fn critic_pass(ctx: &Ctx, leaves: &[String], data: &[J], workers: &[J]) -> Result<Critique, Reject> {
    let space = &ctx.space;
    let schema = ctx.dir.join(format!("critic-{}.schema.json", ctx.ask));
    std::fs::write(&schema, CRITIC_SCHEMA).map_err(|e| Reject::new("storage", e.to_string()))?;
    let mut out = Critique::default();
    let mut note = String::new();
    let mut judged = false;
    for round in 1..=CRITIC_ROUNDS {
        let (_, w) = open()?.read()?;
        let (count, report) = problems(&w, space, leaves, data, workers);
        if round == 1 {
            out.before = count;
        }
        out.after = count;
        // every build gets one look at its picture, which is where a plain page becomes a finished one; more
        // rounds only while the audits still find problems. MEDIUM_CRITIC=off skips the look
        // (what it found missing goes to builders, so it is not a reason to look again)
        if count == 0 && (judged || std::env::var("MEDIUM_CRITIC").is_ok_and(|v| v == "off")) {
            break;
        }
        open()?.build_step(ctx.ask,space,"phase","critic","Checking the screens","active",&format!("Layout review · round {round}"));
        out.rounds = round;
        let log = ctx.dir.join(format!("ask-{}-critic{round}.log", ctx.ask));
        let outline = look(&open()?, &json!({"space": space, "limit": 16000})).map(|o| o["outline"].to_string()).unwrap_or_default();
        open()?.record("critic", "says", space, &format!("pass 3, round {round}: looking at the picture with {count} problems from the audits"));
        let started = if judged {
            // the judging was done in the first round, by the large model with the pictures. What is left is
            // exact: problems the engine names, which the builders' model fixes as it does its own program's
            let prompt = format!("{vocabulary}\n\n{context}\n\nYou are repairing the application '{space}', built by several agents for this request: {text}\n\nThe engine's audits still find these problems (exact; fix every one):\n{report}{note}\n\nAnswer with ops_json, a JSON array of operations in the space '{space}': create, use, patch (\"fields\" to change), move or delete. Change only what these problems need. The engine applies your answer and keeps it only if it leaves fewer problems. done: true when nothing can be fixed (then ops_json is \"[]\"). missing and improve: empty lists. verdict: one line.\n\nThe entities the problems name, as stored:\n{named}\n\nWhat is in the space now (an outline, id kind and box):\n{outline}",
                text = ctx.text, context = with_data(ctx, None), vocabulary = ctx.vocabulary, named = named_in(&w, space, &report));
            medium_store::extra::command_judge(&ctx.agent, &prompt, &log, &schema, &[], false, ctx.build_model.as_deref().or(ctx.think_model.as_deref()))
        } else {
            // one picture of every screen, as a person would go through them
            let screens: Vec<Option<String>> = match w.space(space).ok().and_then(|n| n.get("screen")).and_then(|s| s["shape"].as_array()) {
                Some(a) if a.first().is_some_and(|k| k == "one") => a.iter().skip(1).filter_map(|v| v.as_str()).take(5).map(|v| Some(v.to_string())).collect(),
                _ => vec![None],
            };
            let mut pictures: Vec<PathBuf> = vec![];
            for (i, s) in screens.iter().enumerate() {
                let picture = ctx.dir.join(format!("critic-{}-{round}-{}.png", ctx.ask, i + 1));
                if see(&json!({"space": space, "window": [1280, 800], "screen": s, "out": picture.to_string_lossy()})).is_ok() {
                    pictures.push(picture);
                }
            }
            let shown = if screens.len() > 1 { format!("The attached pictures are its screens in a 1280 × 800 window, in this order: {}.", screens.iter().flatten().cloned().collect::<Vec<_>>().join(", ")) } else { "The attached picture is how it looks in a 1280 × 800 window.".to_string() };
            // completeness before looks: every need of the request is found in what was built, or built now
            let needs = if ctx.needs.is_empty() { String::new() } else {
                format!("The request, as a checklist. Before anything about looks, go through it one by one: for each need, find it in the pictures and the outline and decide whether a person could really do or see it in the application as it stands. A need is met only when it works from the interface: the data has the field, something shows it, and a control changes it. Repair here what is broken or takes a few operations. A need that takes a whole piece of interface (a form, a list, a view) goes in missing by its number and a builder adds it after you: do not write it yourself, your time is short.\n{}\n\n", ctx.needs.iter().enumerate().map(|(i, n)| format!("{}. {n}", i + 1)).collect::<Vec<_>>().join("\n"))
            };
            let prompt = format!("You are the critic of the application '{space}', just built by several agents for this request: {text}\n\n{shown} Judge it as a demanding designer and a person who wants to use it would: does it look and work like finished software at the level the request implies? Look for what is empty, cramped, clipped, misaligned, unreadable, inconsistent between regions, or plainly missing, and for controls that do nothing. The engine's audits (exact; fix every one of these first):\n{report}{note}\n\n{needs}Answer with fixes as ops_json, a JSON array of operations in the space '{space}': create, use, patch (\"fields\" to change), move or delete. Change as little as needed, fix what matters most first, at most about 60 operations. You have what you need here: run no commands and read no files (each one costs the person time and money). The engine has already pressed every control and reports the ones that do nothing; it applies your answer and keeps it only if it leaves fewer problems. done: true when nothing is worth fixing any more (then ops_json may be \"[]\"). missing: the numbers of the needs still not met after the fixes you are giving now, for builders to add (an empty list when all are met or there is no checklist). improve: yours to judge from the pictures, as the designer of this product: up to three places where it falls short of finished commercial software in a way a few operations cannot fix (a region left hollow, a screen with nothing to look at, figures with no context, a list that says too little), each with the id of the region it is in (one of: {regions}) and what belongs there, in a sentence, as you would brief a designer; builders make them after you. An empty list when it is good. verdict: one line on the state of the application.\n\nWhat is in the space now (an outline, id kind and box):\n{outline}\n\n{context}\n\n{vocabulary}",
                text = ctx.text, context = with_data(ctx, None), vocabulary = ctx.vocabulary, needs = needs, regions = leaves.join(", "));
            medium_store::extra::command_judge(&ctx.agent, &prompt, &log, &schema, &pictures.iter().map(|p| p.as_path()).collect::<Vec<_>>(), false, ctx.think_model.as_deref())
        };
        let Some(child) = started.and_then(|c|crate::scheduled(c,medium_store::scheduler::Kind::Build).ok()) else { break };
        let mut child = child;
        let mut read = 0u64;
        let mut ran_out = false;
        loop {
            let said = medium_store::extra::tail_steps(&log, &mut read);
            if !said.is_empty() {
                let mut s = open()?;
                said.iter().for_each(|t| s.record("critic", "says", space, t));
            }
            if !matches!(child.try_wait(),Ok(None)) {
                break;
            }
            if child.elapsed().as_secs() > CRITIC_SECS + if ctx.needs.is_empty() { 0 } else { 60 } || crate::stop_requested() {
                child.stop();
                ran_out = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        if ran_out {
            open()?.record("critic", "refused", space, &format!("round {round} gave no answer in time and was stopped"));
            break;
        }
        let Some(a) = medium_store::extra::structured(&log) else {
            note = "\n\n(Your previous round gave no answer in the required JSON.)".into();
            continue;
        };
        let verdict = a["verdict"].as_str().unwrap_or("").chars().take(160).collect::<String>();
        if !judged {
            judged = true;
            out.missing = a["missing"].as_array().into_iter().flatten().filter_map(J::as_i64).filter(|n| *n >= 1 && *n as usize <= ctx.needs.len()).collect();
            out.verdicts.push(verdict.clone());
            out.improve = a["improve"].as_array().into_iter().flatten().filter_map(|i| Some((i["region"].as_str()?.to_string(), i["what"].as_str()?.trim().to_string()))).filter(|i| !i.1.is_empty()).take(3).collect();
        }
        // the critic writes operations short, as builders do; one that names an entity already there and
        // says no op is a patch of the fields given
        let (_, now) = open()?.read()?;
        let mut ops = as_fixes(ops_in(a["ops_json"].as_str().unwrap_or("[]")).unwrap_or_default(), space, &now);
        ops.retain(|o| o["remove"] != true);
        if ops.is_empty() {
            open()?.record("critic", "says", space, &format!("nothing to change: {verdict}"));
            if a["done"] == true || (count == 0 && out.missing.is_empty()) || !out.improve.is_empty() || !out.missing.is_empty() {
                break;
            }
            continue;
        }
        let mut store = open()?;
        let (rev, w) = store.read()?;
        let tried = apply_batch(&w, &ops).map(|(next, _)| problems(&next, space, leaves, data, workers).0);
        match tried {
            Ok(after) if after <= count => match store.commit(&json!({"base": rev, "author": "critic", "ops": ops})) {
                Ok(_) => {
                    out.applied += ops.len();
                    out.after = after;
                    store.record("critic", "says", space, &format!("applied {} fixes, {count} → {after} problems: {verdict}", ops.len()));
                    note = String::new();
                    // Hand actionable findings to the finishers instead of
                    // repeatedly inspecting an unchanged problem count.
                    if (after==count && (!out.improve.is_empty() || !out.missing.is_empty()))
                        || (a["done"] == true && after == 0 && out.missing.is_empty()) {
                        break;
                    }
                }
                Err(e) => {
                    out.refused += 1;
                    note = format!("\n\n(Your previous fixes were refused when committed: {}.)", rejection(&e));
                }
            },
            Ok(after) => {
                out.refused += 1;
                store.record("critic", "refused", space, &format!("fixes would leave {after} problems where there were {count}"));
                note = format!("\n\n(Your previous fixes were not applied: they would have left {after} problems where there were {count}.)");
            }
            Err(e) => {
                out.refused += 1;
                store.record("critic", "refused", space, &rejection(&e));
                note = format!("\n\n(Your previous fixes were refused by the engine: {}. Fix that.)", rejection(&e));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> World {
        let ops = vec![
            json!({"op": "space", "space": "a"}),
            json!({"op": "create", "space": "a", "id": "root", "node": {"kind": "group", "x": 24, "y": 18, "w": ["-", ["window", "w"], 48], "h": ["-", ["window", "h"], 36], "layout": "row", "gap": 12}}),
            json!({"op": "create", "space": "a", "id": "r_side", "node": {"kind": "group", "in": "root", "layout": "column", "gap": 8, "w": 200, "h": ["-", ["window", "h"], 36], "pad": 14}}),
            json!({"op": "create", "space": "a", "id": "r_main", "node": {"kind": "group", "in": "root", "layout": "column", "gap": 8, "grow": 1}}),
        ];
        apply_batch(&World::empty(), &ops).unwrap().0
    }

#[test]
    fn a_menu_with_an_action_passes_the_check_of_its_region() {
        let mut w = World::empty();
        w.library = serde_json::from_str::<J>(include_str!("../../../worlds/initial.json")).unwrap()["library"].as_object().unwrap().clone().into();
        let (w, _) = apply_batch(&w, &[json!({"op": "space", "space": "a"}), json!({"op": "create", "space": "a", "id": "r_side", "node": {"kind": "group", "layout": "column", "x": 0, "y": 0, "w": 200, "h": 500}}), json!({"op": "create", "space": "a", "id": "shown", "node": {"kind": "state", "value": "All"}})]).unwrap();
        let mut ops = whole_ops(vec![json!({"id": "side_pick", "name": "select", "fields": {"in": "r_side", "action": ["set", "shown", ["@", "side_pick.value", "value"]]}, "args": {"label": "", "options": ["list", "All", "Open"], "selected": 0}})], "a");
        crate::mend::settle(&mut ops, &w.library, w.space("a").unwrap());
        assert_eq!(ops.len(), 2);
        assert_eq!(check_region(&w, "a", &side(), &ops), Ok(()));
        // shown to its builder and answered in part, it is still whole
        assert_eq!(patched(ops.clone(), vec![]), ops);
    }

        fn side() -> Region {
        Region { id: "r_side".into(), title: "Sidebar".into(), role: "channel list".into(), brief: String::new(), strip: false, screen: None, size: [200.0, 504.0], slope: [0.0, 1.0], depth: 1, uses: vec![] }
    }

    #[test]
    fn minor_title_overflow_can_be_fitted_without_another_builder(){
        let mut nav=side();
        nav.role="sidebar nav".into();
        assert!(navigation(&nav));
        let ops=vec![json!({"id":"nav_title","node":{"kind":"text","size":18,"text":"Agency CRM"}})];
        let err="at a 900×540 window: a short label is cut to an ellipsis: Agency CRM needs about 104 px and has 102 nav_title give it more space";
        let fitted=fit_short_labels(&ops,&[err.into()]).unwrap();
        assert_eq!(fitted[0]["node"]["size"].as_f64(),Some(17.));
        assert!(fit_short_labels(&ops,&[err.into(),"overlap".into()]).is_none());
        assert!(fit_short_labels(&ops,&[err.replace("102","50")]).is_none());
    }

    #[test]
    fn a_program_that_stays_in_its_region_passes() {
        let ops = vec![
            json!({"op": "create", "space": "a", "id": "side_open", "node": {"kind": "state", "value": false}}),
            json!({"op": "create", "space": "a", "id": "side_list", "node": {"kind": "group", "in": "r_side", "layout": "column", "gap": 4}}),
            json!({"op": "create", "space": "a", "id": "side_t", "node": {"kind": "text", "in": "side_list", "text": "General", "size": 13, "color": "#eeeeee"}}),
            json!({"op": "create", "space": "a", "id": "side_i", "node": {"kind": "icon", "in": "side_list", "name": "hash", "size": 14}}),
        ];
        assert_eq!(check_region(&frame(), "a", &side(), &ops), Ok(()));
    }

    #[test]
    fn a_tick_that_feeds_an_action_is_refused_and_a_simulation_is_not() {
        let base = |tick: J, action: J| vec![
            json!({"op": "create", "space": "a", "id": "side_sel", "node": {"kind": "state", "value": "c1"}}),
            json!({"op": "create", "space": "a", "id": "side_copy", "node": {"kind": "state", "value": ""}}),
            json!({"op": "create", "space": "a", "id": "side_sent", "node": {"kind": "state", "value": ""}}),
            json!({"op": "create", "space": "a", "id": "side_x", "node": {"kind": "state", "value": 0}}),
            json!({"op": "create", "space": "a", "id": "side_list", "node": {"kind": "group", "in": "r_side", "layout": "column", "gap": 4, "tick": tick}}),
            json!({"op": "create", "space": "a", "id": "side_send", "node": {"kind": "text", "in": "side_list", "text": "Send", "size": 13, "action": action}}),
        ];
        // the composer's mistake: a private copy of the selection, filled by a tick, read by Send
        let copied = base(json!(["set", "side_copy", ["@", "side_sel", "value"]]), json!(["set", "side_sent", ["@", "side_copy", "value"]]));
        let err = check_region(&frame(), "a", &side(), &copied).unwrap_err();
        assert!(err[0].contains("the tick on 'side_list' sets 'side_copy'") && err[0].contains("side_send"), "{err:?}");
        // a simulation no action reads is fine
        let moving = base(json!(["set", "side_x", ["+", ["@", "side_x", "value"], ["dt"]]]), json!(["set", "side_sent", ["@", "side_sel", "value"]]));
        assert_eq!(check_region(&frame(), "a", &side(), &moving), Ok(()));
    }

    #[test]
    fn a_program_still_being_written_gives_its_whole_operations() {
        let whole = "```json\n[{\"id\":\"side_a\",\"kind\":\"state\",\"value\":\"a ] } \\\" b\"},{\"id\":\"side_g\",\"kind\":\"group\",\"in\":\"r_side\",\"action\":[\"set\",\"side_a\",[\"list\",1]]},{\"id\":\"side_t\",\"kind\":\"text\",\"in\":\"side_g\",\"text\":\"x\"}]";
        // cut anywhere, it gives only operations that have closed, and never a wrong one
        let mut most = 0;
        for cut in 0..=whole.len() {
            let (ops, reads) = ops_so_far(&whole[..cut]);
            assert!(reads && ops.len() >= most && ops.iter().all(|o| o["id"].as_str().is_some_and(|i| i.starts_with("side_"))), "at {cut}");
            most = ops.len();
        }
        assert_eq!(most, 3);
        assert_eq!(ops_so_far(whole).0[0]["value"], "a ] } \" b");
        // a split is not a program, and a malformed element stops it there
        assert_eq!(ops_so_far("{\"kind\":\"split\"").1, false);
        let (ops, reads) = ops_so_far("[{\"id\":\"side_a\",\"kind\":\"state\"},{\"id\":\"side_b\",\"x\":[1,2}},{\"id\":\"side_c\"}]");
        assert_eq!((ops.len(), reads), (1, false));
    }

    #[test]
    fn what_was_shown_early_comes_out_as_the_checked_program_goes_in() {
        let early = whole_ops(vec![json!({"id": "side_list", "kind": "group", "in": "r_side", "layout": "column"}), json!({"id": "side_t", "kind": "text", "in": "side_list", "text": "General", "size": 13})], "a");
        let shown = apply_batch(&frame(), &early).unwrap().0;
        // the same ids again would be refused as they stand
        assert!(check_region(&shown, "a", &side(), &early).is_err());
        let clear = unstream("a", &["side_list".to_string(), "side_t".to_string()]);
        let cleared = apply_batch(&shown, &clear).unwrap().0;
        assert_eq!(check_region(&cleared, "a", &side(), &early), Ok(()));
        let whole: Vec<J> = clear.iter().chain(early.iter()).cloned().collect();
        assert!(apply_batch(&shown, &whole).is_ok());
    }

    #[test]
    fn short_answers_are_read_made_whole_and_patched() {
        // a program in the short form, with words and a fence around it and line breaks inside
        let text = "Here it is:\n```json\n[{\"id\":\"side_open\",\"kind\":\"state\",\"value\":false},\n{\"id\":\"side_list\",\"kind\":\"group\",\"in\":\"r_side\",\"layout\":\"column\"},{\"id\":\"side_k\",\"name\":\"kpis\",\"fields\":{\"in\":\"side_list\"},\"args\":{}}]\n```";
        let a = read_answer(text).unwrap();
        assert_eq!(a["kind"], "build");
        let ops = whole_ops(a["ops"].as_array().cloned().unwrap(), "a");
        assert_eq!(ops[0], json!({"op": "create", "space": "a", "id": "side_open", "node": {"kind": "state", "value": false}}));
        assert_eq!(ops[1]["node"], json!({"kind": "group", "in": "r_side", "layout": "column"}));
        assert_eq!((ops[2]["op"].as_str(), ops[2]["name"].as_str(), ops[2]["space"].as_str()), (Some("use"), Some("kpis"), Some("a")));
        // the long form still reads
        let long = whole_ops(vec![json!({"op": "create", "space": "zzz", "id": "side_t", "node": {"kind": "text", "text": "x"}})], "a");
        assert_eq!(long[0], json!({"op": "create", "space": "a", "id": "side_t", "node": {"kind": "text", "text": "x"}}));
        // a split is an object; nonsense is nothing
        assert_eq!(read_answer("{\"kind\":\"split\",\"split_layout\":\"column\",\"parts\":[{\"name\":\"a\"},{\"name\":\"b\"}]}").unwrap()["kind"], "split");
        assert!(read_answer("I could not do it").is_none());
        // a patch replaces in place, removes, and adds at the end
        let patch = whole_ops(vec![json!({"id": "side_list", "kind": "group", "in": "r_side", "layout": "row"}), json!({"id": "side_open", "remove": true}), json!({"id": "side_new", "kind": "text", "in": "side_list", "text": "n"})], "a");
        let merged = patched(ops, patch);
        assert_eq!(merged.iter().map(|o| o["id"].as_str().unwrap()).collect::<Vec<_>>(), ["side_list", "side_k", "side_new"]);
        assert_eq!(merged[0]["node"]["layout"], "row");
        // shown back to its builder in the short form
        assert!(short_ops(&merged).starts_with("[{\"id\":\"side_list\",\"kind\":\"group\""));
    }

    #[test]
    fn a_program_is_refused_with_exact_problems() {
        let w = frame();
        // outside its region, a wrong prefix, an unknown holder
        let ops = vec![
            json!({"op": "create", "space": "a", "id": "side_x", "node": {"kind": "text", "in": "r_main", "text": "x"}}),
            json!({"op": "create", "space": "a", "id": "title", "node": {"kind": "text", "in": "r_side", "text": "x"}}),
            json!({"op": "patch", "space": "a", "id": "r_side", "fields": {"w": 10}}),
        ];
        let p = check_region(&w, "a", &side(), &ops).unwrap_err();
        assert!(p[0].contains("is in 'r_main'"), "{p:?}");
        assert!(p.iter().any(|x| x.contains("must start with 'side_'")), "{p:?}");
        assert!(p.iter().any(|x| x.contains("only create and use")), "{p:?}");
        // the engine's own refusal comes back as it is
        let bad = vec![json!({"op": "create", "space": "a", "id": "side_q", "node": {"kind": "texte", "in": "r_side"}})];
        assert!(!check_region(&w, "a", &side(), &bad).unwrap_err().is_empty());
        // too wide for the region at every window size
        let wide = vec![
            json!({"op": "create", "space": "a", "id": "side_row", "node": {"kind": "group", "in": "r_side", "layout": "row", "gap": 8}}),
            json!({"op": "create", "space": "a", "id": "side_a", "node": {"kind": "text", "in": "side_row", "text": "A very long heading that cannot fit beside the next one at all", "size": 18}}),
            json!({"op": "create", "space": "a", "id": "side_b", "node": {"kind": "text", "in": "side_row", "text": "Another long heading that runs far past the window", "size": 18}}),
            json!({"op": "create", "space": "a", "id": "side_c", "node": {"kind": "rect", "in": "side_row", "w": 1900, "h": 20}}),
        ];
        let p = check_region(&w, "a", &side(), &wide).unwrap_err();
        assert!(p.iter().any(|x| x.contains("outside the frame")), "{p:?}");
    }

    #[test]
    fn sizes_are_lines_in_the_window() {
        let w = frame();
        let m = measure(&w, "a", None, &["r_side".into(), "r_main".into()]);
        assert_eq!(m["r_side"].0[0], 200.0);
        assert_eq!(m["r_side"].1, [0.0, 1.0]);
        assert_eq!(m["r_main"].1[0], 1.0);
        assert_eq!(pinned(200.0, 0.0, "w"), json!(200.0));
        assert_eq!(pinned(640.0, 1.0, "w"), json!(["+", -260.0, ["*", 1.0, ["window", "w"]]]));
    }

    #[test]
    fn answers_are_read_leniently() {
        assert_eq!(ops_in("[{\"op\": \"create\"}] trailing words").map(|o| o.len()), Some(1));
        assert_eq!(ops_in("{\"op\": 1}"), None);
        let mut ops = vec![json!({"op": "create", "id": "a_t", "node": {"kind": "text", "text": "x", "placeholder": "Search", "border": 1}})];
        assert_eq!(drop_unknown_fields(&mut ops), vec!["a_t.placeholder", "a_t.border"]);
        assert_eq!(ops[0]["node"], json!({"kind": "text", "text": "x"}));
    }

    #[test]
    fn one_miscounted_bracket_is_mended() {
        let good = r#"[{"op":"create","node":{"text":["if",["eq",["get",["var","m"],1],2],"a","b"]}},{"op":"create","node":{"x":1}}]"#;
        let extra = good.replacen(r#"],2]"#, r#"]],2]"#, 1);
        let missing = good.replacen(r#"],2],"a""#, r#",2],"a""#, 1);
        assert!(serde_json::from_str::<J>(&extra).is_err() && serde_json::from_str::<J>(&missing).is_err());
        assert_eq!(ops_in(&extra).map(|o| o.len()), Some(2));
        assert_eq!(ops_in(&missing).map(|o| o.len()), Some(2));
    }

    /// Mends recorded answers: MEND_FILES lists Codex answer files (.json) separated by ':'.
    #[test]
    #[ignore]
    fn recorded_answers_are_mended() {
        for f in std::env::var("MEND_FILES").unwrap_or_default().split(':').filter(|f| !f.is_empty()) {
            let a: J = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
            println!("{f}: {:?}", ops_in(a["ops_json"].as_str().unwrap()).map(|o| o.len()));
        }
    }
}

#[cfg(test)]
mod salvage_tests {
    use super::*;
    #[test]
    fn a_program_with_broken_brackets_keeps_what_reads_and_names_the_rest() {
        let text = r#"[{"id":"a","kind":"group","layout":"row"},{"id":"b","kind":"text","in":"a","text":["cat",["get",["item"],0]," x"]]]]},{"id":"c","kind":"text","in":"a","text":"{\"id\" inside text}"},{"id":"d","kind":"rect","in":"a","w":["+",1,[2}]"#;
        let (good, bad) = salvage(text).unwrap();
        assert_eq!(good.iter().map(|o| o["id"].as_str().unwrap()).collect::<Vec<_>>(), vec!["a", "b", "c", "d"]);
        // b's stray brackets are repaired in place; d cannot be, so only d is asked for again
        assert_eq!(bad, vec!["d".to_string()]);
        assert!(good[1]["text"].is_array());
        assert_eq!(good[2]["text"], "{\"id\" inside text}");
    }

    #[test]
    fn a_finisher_repairs_its_program_by_naming_what_changes() {
        let (w, _) = apply_batch(&World::empty(), &[json!({"op": "space", "space": "a"}), json!({"op": "create", "space": "a", "id": "title", "node": {"kind": "text", "text": "Orders", "size": 20}})]).unwrap();
        let first = as_fixes(vec![json!({"id": "title", "size": 18, "text": "Open orders"}), json!({"id": "orders_x1", "kind": "text", "text": "a", "size": 12}), json!({"id": "orders_x2", "kind": "text", "text": "b", "size": 12})], "a", &w);
        // it is shown its program with what each operation does, and answers in the same form
        let shown: J = serde_json::from_str(&short_ops(&first)).unwrap();
        assert_eq!((&shown[0]["op"], &shown[0]["fields"]["size"], shown[1].get("op")), (&json!("patch"), &json!(18), None));
        let answer = as_fixes(vec![json!({"id": "title", "fields": {"size": 16, "text": "Open orders"}}), json!({"id": "orders_x2", "remove": true})], "a", &w);
        let ops = patched(first, answer);
        let (next, faults) = apply_batch(&w, &ops).unwrap();
        let nodes = next.space("a").unwrap();
        assert!(faults.is_empty() && nodes.contains_key("orders_x1") && !nodes.contains_key("orders_x2"));
        assert_eq!((&nodes["title"]["size"], &nodes["title"]["text"]), (&json!(16), &json!("Open orders")));
    }
}
