//! Computational Medium kernel.
//!
//! A world is a set of spaces; a space is an ordered set of entities; an entity is a set of
//! fields; a field is a literal or a pure expression over other fields. Everything else
//! (controls, charts, tools) is composed from those. This crate has no I/O.
pub mod date;
pub mod each;
pub mod icons;
pub mod expr;
pub mod layout;
#[doc(hidden)]
pub mod live;
mod spaces;
pub use spaces::Spaces;
pub mod native;
pub mod records;
pub mod shape;
pub mod svg;
pub mod value;

use expr::{Compiler, Eval, Expr};
use serde_json::{Map, Value as J, json};
use std::collections::HashMap;
use std::sync::Arc;
pub use value::Value;

pub const PROTOCOL: u32 = 2;
pub const MAX_ENTITIES: usize = 50_000;
pub const MAX_SPACES: usize = 256;
pub const MAX_BATCH: usize = 2048;

pub const KINDS: &[(&str, &str)] = &[
    ("text", "text anchored at (x, y); fields text, size, color, font (sans, serif or mono), weight (100 to 900), spacing (extra pixels between letters, for small capital labels), align (left, center or right of the anchor), w (wrap lines to this width), lines (the most lines shown; what does not fit ends in an ellipsis)"),
    ("rect", "box at (x, y) of size (w, h), corner radius; color fills it, or with fill given, fill fills and color strokes at width; shade (a list of colours) fills with a gradient at angle degrees (90 is top to bottom); shadow gives a soft shadow of that blur"),
    ("ellipse", "ellipse inside the box (x, y, w, h); color and fill as for rect"),
    ("line", "segment from (x, y) by delta (w, h); color, width"),
    ("path", "line through points, a list of [x, y] pairs, offset by (x, y); color and width for the stroke, fill, closed; smooth draws a curve through the points; dash makes the stroke dashed; fill or shade fills it, down to y = baseline when that is given (an area chart in one entity)"),
    ("dots", "a small square at each of points, a list of [x, y] pairs offset by (x, y); size is the side of a square; for scatter plots and dot-matrix figures"),
    ("state", "invisible; holds value; with `source` naming a data source the person has granted, the value is that file's contents, kept current. With `shared` (a short name such as \"customers\") it is one of the company's records: every state in any space with the same shared name and the same shape holds the same value, so a change made in one application shows in the others, and a new one starts with what the company already has"),
    ("group", "a container at (x, y); entities whose `in` names it live inside it. With layout (row, column or grid) it places them itself using gap, pad, align and justify, and sizes itself to them unless w and h are given; a member's grow takes a share of spare room. With fill or color it draws itself as a panel (radius, width)"),
    ("link", "a relationship drawn from the centre of entity `from` to the centre of entity `to`; color, width, label"),
    ("portal", "a live miniature of another `space` inside the box (x, y, w, h); entering it navigates there"),
    ("image", "a picture filling the box (x, y, w, h); src names an image the person has granted (an expression, so a repeated row can pick its own); fit is cover (default: fills the box, cropping), contain (all of it, inside the box) or fill (stretched); radius rounds its corners (half the size makes a circle, for avatars); opacity. Until the image is granted it shows as a plain tile"),
    ("icon", "a line icon at (x, y), size by size (default 20); name picks it from the built-in set (see `discover`), color strokes it at width (default 2 on a 24 grid)"),
    ("worker", "invisible; hands work to an AI harness when an action runs it with [\"run\", id, prompt]. Fields: mode (\"answer\": returns a value into the state named by `into`, checked against the shape in `returns` (with append true, each answer is added to the list in `into`); \"build\": builds or changes the space named by `target`; \"folder\": works with its own tools on the files in `folder`, an absolute path the person allows), brief (standing instructions), harness (codex, claude or any), thread (\"keep\" continues one conversation across runs, \"fresh\" starts anew each time), timeout (seconds). A worker can also start itself, as a member of staff does: every (seconds between runs, at least 60: 86400 is daily), when (the id of a state: it runs each time that state's value changes, for example when a record is added), task (what it is asked on those runs), label (its job title, shown to the person). Creating one also creates its members id.status, id.steps (what it is doing, newest last), id.output, id.error, id.files (for a folder worker, the files it changed: rows of [path, change]) and id.request"),
];
pub const FIELDS: &[&str] = &["kind", "x", "y", "w", "h", "size", "color", "text", "value", "action", "label", "width", "points", "fill", "closed", "opacity", "in", "scale", "from", "to", "space", "drag", "edit", "of", "radius", "font", "weight", "spacing", "align", "source", "layout", "gap", "pad", "justify", "cols", "grow", "each", "shade", "angle", "shadow", "smooth", "dash", "baseline", "tick", "shape", "show", "scroll", "harness", "mode", "brief", "every", "when", "task", "target", "into", "timeout", "returns", "append", "folder", "thread", "role", "name", "over", "side", "keys", "src", "fit", "lines", "shared", "secret"];
/// Fields that name other things. They are literal text, never expressions.
pub const NAMING: &[&str] = &["in", "from", "to", "space", "edit", "of", "source", "into", "over"];
/// The member states every worker has, with their starting values. The runner writes them.
pub const WORKER_MEMBERS: &[(&str, &str)] = &[("status", "\"idle\""), ("steps", "[\"list\"]"), ("output", "\"\""), ("error", "\"\""), ("files", "[\"list\"]"), ("request", "[\"list\", 0, \"\"]")];
pub const WORKER_STATUS: &[&str] = &["idle", "queued", "waiting", "running", "done", "failed", "stopping", "stopped"];

/// Fields that hold behaviour rather than a value.
pub const BEHAVIOUR: &[&str] = &["action", "drag", "tick"];

pub fn is_ident(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 64 && b[0].is_ascii_alphabetic() && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
}

/// A refused operation. Nothing was changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Reject {
    pub code: &'static str,
    pub message: String,
    /// Index of the failing operation in its batch.
    pub op: Option<usize>,
    /// Where: "space/entity.field".
    pub at: Option<String>,
    pub hint: Option<String>,
}
impl Reject {
    pub fn new(code: &'static str, message: impl Into<String>) -> Reject {
        Reject { code, message: message.into(), op: None, at: None, hint: None }
    }
    pub fn at(mut self, at: impl Into<String>) -> Reject {
        if self.at.is_none() {
            self.at = Some(at.into());
        }
        self
    }
    pub fn hint(mut self, hint: impl Into<String>) -> Reject {
        self.hint = Some(hint.into());
        self
    }
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("error".into(), self.code.into());
        m.insert("message".into(), self.message.clone().into());
        if let Some(i) = self.op {
            m.insert("op".into(), i.into());
        }
        if let Some(a) = &self.at {
            m.insert("at".into(), a.clone().into());
        }
        if let Some(h) = &self.hint {
            m.insert("hint".into(), h.clone().into());
        }
        J::Object(m)
    }
}
type Res<T> = Result<T, Reject>;

/// The prefix of a fault that breaks a declared shape. A batch that introduces one is refused.
pub const CONTRACT: &str = "breaks its shape: ";

/// A field whose current value is a fault. Reported with every commit; never a reason to refuse one.
#[derive(Clone, Debug, PartialEq)]
pub struct FaultNote {
    pub at: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct World {
    pub spaces: Spaces,
    pub library: Arc<Map<String, J>>,
}

impl World {
    pub fn empty() -> World {
        let mut spaces = Spaces::new();
        spaces.insert("origin".into(), json!({}));
        World { spaces, library: Default::default() }
    }
    pub fn from_json(j: J) -> Res<World> {
        let bad = || Reject::new("unsupported_world", "a world is {\"version\": 1, \"spaces\": {...}, \"library\": {...}}");
        let J::Object(mut m) = j else { return Err(bad()) };
        if m.get("version") != Some(&json!(1)) || m.len() != 3 {
            return Err(bad());
        }
        match (m.remove("spaces"), m.remove("library")) {
            (Some(J::Object(spaces)), Some(J::Object(library))) => Ok(World { spaces: spaces.into_iter().collect(), library: Arc::new(library) }),
            _ => Err(bad()),
        }
    }
    pub fn to_json(&self) -> J {
        json!({ "version": 1, "spaces": self.spaces.to_map(), "library": &*self.library })
    }
    pub fn space(&self, name: &str) -> Res<&Map<String, J>> {
        self.spaces.get(name).and_then(J::as_object).ok_or_else(|| {
            Reject::new("unknown_space", format!("there is no space \"{name}\"")).hint(format!("spaces: {}", self.spaces.keys().cloned().collect::<Vec<_>>().join(", ")))
        })
    }
    fn space_mut(&mut self, name: &str) -> Res<&mut Map<String, J>> {
        let hint = format!("spaces: {}", self.spaces.keys().cloned().collect::<Vec<_>>().join(", "));
        self.spaces.get_mut(name).and_then(J::as_object_mut).ok_or_else(|| Reject::new("unknown_space", format!("there is no space \"{name}\"")).hint(hint))
    }

    /// Checks every space. Returns the fields currently holding faults.
    pub fn validate(&self) -> Res<Vec<FaultNote>> {
        self.validate_some(None)
    }

    /// Checks the named spaces only (all when `None`). Untouched spaces cannot have become invalid.
    pub fn validate_some(&self, only: Option<&std::collections::HashSet<String>>) -> Res<Vec<FaultNote>> {
        self.validate_as(only, true)
    }
    /// `templates`: also check repeated groups that have no items yet, as every change to structure must.
    fn validate_as(&self, only: Option<&std::collections::HashSet<String>>, templates: bool) -> Res<Vec<FaultNote>> {
        if !self.spaces.contains_key("origin") {
            return Err(Reject::new("unsupported_world", "the space \"origin\" must exist"));
        }
        if self.spaces.len() > MAX_SPACES || self.library.len() > MAX_SPACES {
            return Err(Reject::new("limit", format!("at most {MAX_SPACES} spaces and {MAX_SPACES} capabilities")));
        }
        let mut faults = vec![];
        for (name, entry) in self.library.iter() {
            if entry["type"] == "function" {
                check_function(name, entry, &self.library)?;
            }
        }
        for (name, nodes) in &self.spaces {
            if only.is_some_and(|o| !o.contains(name)) {
                continue;
            }
            if !is_ident(name) {
                return Err(Reject::new("invalid_identifier", format!("\"{name}\" is not a valid space name")));
            }
            let nodes = nodes.as_object().ok_or_else(|| Reject::new("unsupported_world", "a space is an object of entities").at(name.as_str()))?;
            if !templates {
                if let Some(found) = live::faults(nodes, &self.library, &|d| self.spaces.contains_key(d)) {
                    faults.extend(found.into_iter().map(|f| FaultNote { at: format!("{name}/{}", f.at), message: f.message }));
                    continue;
                }
            }
            let p = if templates { project(nodes, &self.library, 0.0) } else { project_quick(nodes, &self.library) }.map_err(|r| prefix(r, name))?;
            let mut lost: Option<(usize, String)> = None;
            p.leads_to(|e, d| {
                if !self.spaces.contains_key(d) && lost.as_ref().is_none_or(|l| e < l.0) {
                    lost = Some((e, d.to_string()));
                }
            });
            if let Some((e, d)) = lost {
                return Err(Reject::new("unknown_destination", format!("\"{d}\" is not a space")).at(format!("{name}/{}", p.ids[e])).hint(format!("spaces: {}", self.spaces.keys().cloned().collect::<Vec<_>>().join(", "))));
            }
            faults.extend(p.faults.into_iter().map(|f| FaultNote { at: format!("{name}/{}", f.at), message: f.message }));
        }
        Ok(faults)
    }
}

fn prefix(mut r: Reject, space: &str) -> Reject {
    r.at = Some(match r.at {
        Some(a) => format!("{space}/{a}"),
        None => space.to_string(),
    });
    r
}

/// What only a viewer knows: how large its window is, and where the pointer and the keyboard are. Expressions
/// read it as ["window", "w"], ["hover"], ["pressed"] and ["focus"]; everywhere else it is the default, so
/// validation and history never depend on it.
#[derive(Clone, Debug)]
pub struct Ambient {
    pub window: [f64; 2],
    pub hover: Option<String>,
    pub pressed: Option<String>,
    pub focus: Option<String>,
}
impl Default for Ambient {
    fn default() -> Ambient {
        Ambient { window: [900.0, 540.0], hover: None, pressed: None, focus: None }
    }
}

/// Whether a key press matches a `keys` field such as "cmd+k", "shift+enter" or "/". `key` is the key's
/// name in lower case ("k", "enter", "escape", "arrowdown", "/"); cmd also matches ctrl.
pub fn keys_match(spec: &str, key: &str, cmd: bool, shift: bool, alt: bool) -> bool {
    let spec = spec.to_lowercase();
    let mut parts: Vec<&str> = spec.split('+').map(str::trim).collect();
    let Some(last) = parts.pop() else { return false };
    let (mut want_cmd, mut want_shift, mut want_alt) = (false, false, false);
    for m in parts {
        match m {
            "cmd" | "ctrl" | "meta" | "mod" => want_cmd = true,
            "shift" => want_shift = true,
            "alt" | "option" | "opt" => want_alt = true,
            _ => return false,
        }
    }
    let name = match last { "esc" => "escape", "return" => "enter", "down" => "arrowdown", "up" => "arrowup", "left" => "arrowleft", "right" => "arrowright", "plus" => "+", "space" => " ", other => other };
    // a printable key that needs shift (such as ? or +) matches without naming shift
    let printable = name.chars().count() == 1 && !name.chars().all(|c| c.is_ascii_alphanumeric());
    name == key && want_cmd == cmd && want_alt == alt && (want_shift == shift || printable)
}

fn keys_ok(spec: &str) -> bool {
    let spec = spec.to_lowercase();
    let mut parts: Vec<&str> = spec.split('+').map(str::trim).collect();
    let Some(last) = parts.pop() else { return false };
    parts.iter().all(|m| ["cmd", "ctrl", "meta", "mod", "shift", "alt", "option", "opt"].contains(m))
        && (last.chars().count() == 1 || ["enter", "return", "escape", "esc", "tab", "backspace", "delete", "space", "up", "down", "left", "right", "arrowup", "arrowdown", "arrowleft", "arrowright", "home", "end", "pageup", "pagedown", "plus"].contains(&last) || (last.starts_with('f') && last[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n))))
}

/// The fields of one entity with their values, in the order they were written. Behaviour (`action`, `drag`, `tick`)
/// is not here: see `Projection::action`.
pub type Row = Arc<Vec<(&'static str, Value)>>;

/// Names hash many times in every projection, and come from the world being drawn, not from an attacker: a plain
/// multiplicative hash is several times faster than the standard one.
#[derive(Clone, Copy, Default)]
pub struct Quick(u64);
impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..part.len()].copy_from_slice(part);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn write_u8(&mut self, b: u8) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}
pub type Index = HashMap<String, usize, std::hash::BuildHasherDefault<Quick>>;

/// What of a projection depends only on which entities there are, shared between one projection and the next for
/// as long as that stays the same.
struct Frame {
    /// Per entity: whether it has an action.
    acts: Vec<bool>,
    /// Entities by the group they are in: the members of `g` are `members[starts[g]..starts[g + 1]]`.
    starts: Vec<u32>,
    members: Vec<u32>,
    /// The scrolling groups, and the groups that float over another part.
    scrolling: Vec<u32>,
    floating: Vec<u32>,
    made: Made,
}
/// Where an entity's stored fields are, for those who ask for one.
enum Made {
    /// The entities themselves: the stored ones, or with every repeated group unrolled.
    Nodes(Map<String, J>),
    /// One copy of a template's members per item, written out only when asked for.
    Copies(live::Copies),
}
impl Frame {
    fn new(parent: &[Option<usize>], rows: &[Row], acts: Vec<bool>, made: Made) -> Frame {
        let n = parent.len();
        let mut starts = vec![0u32; n + 2];
        for g in parent.iter().flatten() {
            starts[g + 2] += 1;
        }
        for i in 2..n + 2 {
            starts[i] += starts[i - 1];
        }
        let mut members = vec![0u32; starts[n + 1] as usize];
        for (e, g) in parent.iter().enumerate() {
            if let Some(g) = g {
                members[starts[g + 1] as usize] = e as u32;
                starts[g + 1] += 1;
            }
        }
        starts.truncate(n + 1);
        let with = |k: &str| (0..n as u32).filter(|&e| rows[e as usize].iter().any(|(f, _)| *f == k)).collect();
        Frame { acts, starts, members, scrolling: with("scroll"), floating: with("over"), made }
    }
}

/// A space with every field evaluated.
pub struct Projection {
    pub ids: Arc<Vec<String>>,
    /// Per entity, in declaration order: (field, value).
    pub rows: Vec<Row>,
    pub faults: Vec<FaultNote>,
    /// Index of the enclosing group, if any.
    pub parent: Arc<Vec<Option<usize>>>,
    /// Geometry decided by layout, per entity: [x, y, w, h] in its parent's coordinates. None where the entity places itself.
    pub layout: Vec<Option<[f64; 4]>>,
    /// The width layout wrapped a text to, if it had to.
    pub wrap: Vec<Option<f64>>,
    /// Text a person types into: only there may a long word be broken across lines (elsewhere it ends in an ellipsis).
    pub edits: Arc<Vec<bool>>,
    /// The most lines a text is shown on where its row is too short for all of it (0: no limit from layout);
    /// the rest ends in an ellipsis, as with `lines`.
    pub most: Vec<usize>,
    /// A group holding fixed-size content wider than the room its container gave it is drawn smaller by this
    /// factor, so a chart or a canvas made for 440 pixels fits a 240 pixel panel instead of running past it.
    pub fit: Vec<f64>,
    /// True when any field reads the clock, so a viewer must re-project as time passes.
    pub uses_time: bool,
    /// True when any field reads hover, pressed or focus, so a viewer must re-project as the pointer moves.
    pub uses_pointer: bool,
    /// True when any field reads the window's size: the space fills whatever window shows it.
    pub uses_window: bool,
    /// The window size this projection was made for.
    pub window: [f64; 2],
    hot: Arc<Vec<u8>>,
    pub index: Arc<Index>,
    /// How far each scrolling group's content is scrolled, by entity index. The viewer sets this; it is
    /// never stored, so scrolling is the person's own view and not a change to the world.
    pub offsets: HashMap<usize, f64>,
    frame: Arc<Frame>,
}

impl Projection {
    pub fn get(&self, id: &str, field: &str) -> Option<&Value> {
        let e = *self.index.get(id)?;
        self.rows[e].iter().find(|(k, _)| *k == field).map(|(_, v)| v)
    }
    pub fn row(&self, id: &str) -> Option<&[(&'static str, Value)]> {
        self.index.get(id).map(|&e| self.rows[e].as_slice())
    }
    /// Whether the entity has an action: something happens when it is pressed.
    pub fn acts(&self, e: usize) -> bool {
        self.frame.acts[e]
    }
    /// The entity's action. In a copy made by a repeated group, its item and fellow members are filled in.
    pub fn action(&self, e: usize) -> Option<J> {
        if !self.frame.acts[e] {
            return None;
        }
        match &self.frame.made {
            Made::Nodes(m) => m.get(&self.ids[e])?.get("action").cloned(),
            Made::Copies(c) => c.field(e, "action"),
        }
    }
    /// The stored fields of one entity as projected: a copy made by a repeated group (`member.0`, `member.1`, ...)
    /// is written out from its template.
    pub fn node(&self, id: &str) -> Option<J> {
        match &self.frame.made {
            Made::Nodes(m) => m.get(id).cloned(),
            Made::Copies(c) => c.node(*self.index.get(id)?, &self.rows),
        }
    }
    /// Every entity as projected: each stored template replaced by one copy of its members per item.
    pub fn nodes(&self) -> std::borrow::Cow<'_, Map<String, J>> {
        match &self.frame.made {
            Made::Nodes(m) => std::borrow::Cow::Borrowed(m),
            Made::Copies(c) => std::borrow::Cow::Owned((0..self.ids.len()).filter_map(|e| Some((self.ids[e].clone(), c.node(e, &self.rows)?))).collect()),
        }
    }
    /// The entities directly inside a group, in the order declared.
    pub fn members(&self, g: usize) -> impl Iterator<Item = usize> + '_ {
        self.frame.members[self.frame.starts[g] as usize..self.frame.starts[g + 1] as usize].iter().map(|&e| e as usize)
    }
    /// The one editable text a group holds directly: an input box is typed into wherever it is clicked.
    pub fn sole_edit(&self, g: usize) -> Option<usize> {
        let mut inside = self.members(g).filter(|&e| self.edits[e]);
        inside.next().filter(|_| inside.next().is_none())
    }
    /// The groups whose content scrolls, or may.
    pub fn scrolling(&self) -> impl Iterator<Item = usize> + '_ {
        self.frame.scrolling.iter().map(|&e| e as usize)
    }
    /// The groups that float over another part, shown or not.
    pub fn popovers(&self) -> impl Iterator<Item = usize> + '_ {
        self.frame.floating.iter().map(|&e| e as usize).filter(|&e| self.floats(e))
    }
    /// The spaces this one leads to, by entity.
    fn leads_to(&self, mut each: impl FnMut(usize, &str)) {
        let mut say = |e: usize, a: Option<&J>, space: Option<&str>| {
            let mut dests = vec![];
            if let Some(a) = a {
                destinations(a, &mut dests);
            }
            dests.iter().map(String::as_str).chain(space).for_each(|d| each(e, d));
        };
        match &self.frame.made {
            Made::Nodes(m) => {
                for (e, (_, n)) in m.iter().enumerate() {
                    say(e, n.get("action"), if n["kind"] == "portal" { n["space"].as_str() } else { None });
                }
            }
            Made::Copies(c) => c.leads_to(say),
        }
    }
    pub fn text(&self, e: usize, field: &str) -> Option<String> {
        self.rows[e].iter().find(|(k, _)| *k == field).map(|(_, v)| v.text())
    }
    pub fn num(&self, e: usize, field: &str, default: f64) -> f64 {
        self.rows[e].iter().find(|(k, _)| *k == field).and_then(|(_, v)| v.num()).unwrap_or(default)
    }
    pub fn kind(&self, e: usize) -> &str {
        match self.rows[e].iter().find(|(k, _)| *k == "kind") {
            Some((_, Value::Str(s))) => s,
            _ => "",
        }
    }
    /// Where a navigation action leads: the space it names, or the text its expression gives now (a
    /// directory row opens the application its record names).
    pub fn destination(&self, to: &J, library: &Map<String, J>) -> Option<String> {
        if let Some(s) = to.as_str() {
            return Some(s.to_string());
        }
        let seen = Seen::default();
        let e = Compiler::new(&|id, f| self.slot(&seen, id, f), library).compile(to, 0).ok()?;
        match self.eval_here(&seen.0.borrow()).eval(&e) {
            Value::Str(s) if is_ident(&s) => Some(s.to_string()),
            _ => None,
        }
    }
    /// Resolved fields of one entity as JSON, including its action.
    pub fn resolved(&self, id: &str) -> Option<J> {
        let e = *self.index.get(id)?;
        let mut m: Map<String, J> = self.rows[e].iter().map(|(k, v)| (k.to_string(), v.to_json())).collect();
        if let Some(a) = self.action(e) {
            m.insert("action".into(), a);
        }
        Some(J::Object(m))
    }
    /// Position and size in the parent's coordinates: from layout where it applies, otherwise the entity's own fields.
    pub fn geom(&self, e: usize) -> (f64, f64, f64, f64) {
        match self.layout[e] {
            Some(l) => (l[0], l[1], l[2], l[3]),
            None => (self.num(e, "x", 0.0), self.num(e, "y", 0.0), self.num(e, "w", 0.0), self.num(e, "h", 0.0)),
        }
    }
    pub fn field(&self, e: usize, field: &str) -> Option<&Value> {
        self.rows[e].iter().find(|(k, _)| *k == field).map(|(_, v)| v)
    }
    /// True when the entity, or any group around it, has a `show` that is false: it is neither laid out nor drawn.
    pub fn hidden(&self, e: usize) -> bool {
        let mut at = Some(e);
        let mut guard = 0;
        while let Some(i) = at {
            if self.field(i, "show").is_some_and(|v| !v.truthy()) {
                return true;
            }
            at = self.parent[i];
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        false
    }
    /// A scrolling group whose newest content is at the bottom: `"scroll": "end"`.
    pub fn scrolls_from_end(&self, e: usize) -> bool {
        self.text(e, "scroll").as_deref() == Some("end")
    }
    /// The innermost scrolling group with room to move whose box holds the point (in the space's units): for a
    /// wheel over a spot where nothing is drawn, such as a page's margins or the gap between two cards.
    pub fn scroller_at(&self, x: f64, y: f64) -> Option<usize> {
        self.frame.scrolling.iter().map(|&e| e as usize)
            .filter(|&e| self.field(e, "scroll").is_some_and(Value::truthy) && !self.hidden(e))
            .filter(|&e| self.content_height(e) - self.geom(e).3 > 0.0)
            .filter_map(|e| self.bounds(e).filter(|b| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]).map(|b| (e, (b[2] - b[0]) * (b[3] - b[1]))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(e, _)| e)
    }
    /// The nearest group around the entity whose content scrolls (`scroll` true), if any.
    /// A popover, and everything in it, floats free of any scrolling group it is declared in.
    pub fn scroller(&self, e: usize) -> Option<usize> {
        if self.floats(e) {
            return None;
        }
        let mut up = self.parent[e];
        let mut guard = 0;
        while let Some(g) = up {
            if self.field(g, "scroll").is_some_and(Value::truthy) {
                return Some(g);
            }
            if self.floats(g) {
                return None;
            }
            up = self.parent[g];
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        None
    }
    /// How tall a scrolling group's content is, in its own coordinates.
    pub fn content_height(&self, g: usize) -> f64 {
        if self.hidden(g) {
            return self.num(g, "pad", 0.0);
        }
        self.members(g).filter(|&k| !self.field(k, "show").is_some_and(|v| !v.truthy())).map(|k| { let (_, y, _, h) = self.geom(k); y + h }).fold(0.0, f64::max) + self.num(g, "pad", 0.0)
    }
    /// Where an entity's own coordinates land in the space: (scale, offset x, offset y), through every enclosing group.
    /// True for a popover: a group with `over`, placed in space coordinates beside its anchor, above everything.
    pub fn floats(&self, e: usize) -> bool {
        self.kind(e) == "group" && self.field(e, "over").is_some()
    }
    /// The popover this entity is in (or is), if any.
    pub fn popover_of(&self, e: usize) -> Option<usize> {
        let mut at = Some(e);
        for _ in 0..66 {
            let i = at?;
            if self.floats(i) {
                return Some(i);
            }
            at = self.parent[i];
        }
        None
    }
    pub fn placement(&self, e: usize) -> (f64, f64, f64) {
        let (mut s, mut ox, mut oy) = (1.0, 0.0, 0.0);
        let mut up = if self.floats(e) { None } else { self.parent[e] };
        let mut guard = 0;
        while let Some(g) = up {
            let gs = self.num(g, "scale", 1.0) * self.fit.get(g).copied().unwrap_or(1.0);
            let (gx, gy, ..) = self.geom(g);
            oy -= self.offsets.get(&g).copied().unwrap_or(0.0);
            ox = gx + ox * gs;
            oy = gy + oy * gs;
            s *= gs;
            up = if self.floats(g) { None } else { self.parent[g] };
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        (s, ox, oy)
    }
    /// Bounding box in space coordinates: [left, top, right, bottom]. None for things with no extent.
    pub fn bounds(&self, e: usize) -> Option<[f64; 4]> {
        let (x, y, lw, lh) = self.geom(e);
        if self.layout[e].is_some() && !matches!(self.kind(e), "state" | "link") {
            let (s, ox, oy) = self.placement(e);
            return Some([ox + x * s, oy + y * s, ox + (x + lw) * s, oy + (y + lh) * s]);
        }
        let local = match self.kind(e) {
            "state" | "group" => return None,
            "link" => {
                let (a, b) = (self.centre_of(self.text(e, "from")?.as_str())?, self.centre_of(self.text(e, "to")?.as_str())?);
                return Some([a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]);
            }
            "text" => {
                let size = self.num(e, "size", 16.0);
                let text = self.text(e, "text").unwrap_or_default();
                let cols = text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
                // the kernel has no fonts: this is an estimate, good enough for queries; the renderer measures exactly
                let per = layout::Font::of(self, e).per(size);
                let wrap = self.num(e, "w", 0.0);
                if wrap > 0.0 && cols * per > wrap {
                    return {
                        let lines = (cols * per / wrap).ceil();
                        let (s, ox, oy) = self.placement(e);
                        Some([ox + x * s, oy + y * s, ox + (x + wrap) * s, oy + (y + size * 1.25 * lines) * s])
                    };
                }
                let w = cols * per;
                let shift = match self.text(e, "align").as_deref() { Some("center") => w / 2.0, Some("right") => w, _ => 0.0 };
                [x - shift, y, x - shift + w, y + size * 1.25 * text.lines().count().max(1) as f64]
            }
            "icon" => {
                let size = self.num(e, "size", 20.0);
                [x, y, x + size, y + size]
            }
            "path" | "dots" => {
                let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                if let Some(Value::List(l)) = self.field(e, "points") {
                    for pt in l.iter() {
                        if let Value::List(xy) = pt {
                            let (px, py) = (x + xy[0].num().unwrap_or(0.0), y + xy[1].num().unwrap_or(0.0));
                            b = [b[0].min(px), b[1].min(py), b[2].max(px), b[3].max(py)];
                        }
                    }
                }
                if !b[0].is_finite() {
                    return None;
                }
                b
            }
            _ => {
                let (w, h) = (self.num(e, "w", 0.0), self.num(e, "h", 0.0));
                [x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)]
            }
        };
        let (s, ox, oy) = self.placement(e);
        Some([ox + local[0] * s, oy + local[1] * s, ox + local[2] * s, oy + local[3] * s])
    }
    pub fn centre_of(&self, id: &str) -> Option<(f64, f64)> {
        let e = *self.index.get(id)?;
        if self.kind(e) == "link" {
            return None;
        }
        match self.bounds(e) {
            Some(b) => Some(((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)),
            None => {
                let (s, ox, oy) = self.placement(e);
                let (x, y, ..) = self.geom(e);
                Some((ox + x * s, oy + y * s))
            }
        }
    }
    /// Evaluates an action or drag behaviour against this projection: the (target, literal) writes it would make.
    pub fn run_behaviour(&self, behaviour: &J, library: &Map<String, J>, pointer: Option<[f64; 2]>, typed: Option<&Value>) -> Res<Vec<(String, J)>> {
        let seen = Seen::default();
        let mut out = vec![];
        run_into(behaviour, &|e| self.value_of(&seen, e, library, pointer, typed), &mut out)?;
        out.into_iter().map(|(t, v)| Ok((t, v.to_literal().ok_or_else(|| Reject::new("action_fault", format!("the action produced {}", v.text())))?))).collect()
    }
    /// Evaluates the condition of an action's if against this projection.
    pub fn truth(&self, cond: &J, library: &Map<String, J>, pointer: Option<[f64; 2]>, typed: Option<&Value>) -> Res<bool> {
        holds(self.value_of(&Seen::default(), cond, library, pointer, typed)?)
    }
    fn value_of(&self, seen: &Seen, j: &J, library: &Map<String, J>, pointer: Option<[f64; 2]>, typed: Option<&Value>) -> Res<Value> {
        let r = |id: &str, f: &str| self.slot(seen, id, f);
        let mut c = Compiler::new(&r, library);
        c.pointer_ok = pointer.is_some();
        c.typed_ok = typed.is_some();
        let e: Expr = c.compile(j, 0).map_err(|m| Reject::new("invalid_expression", m))?;
        let slots = seen.0.borrow();
        let mut ev = self.eval_here(&slots);
        ev.pointer = pointer.unwrap_or([0.0; 2]);
        ev.typed = typed.cloned();
        Ok(ev.eval(&e))
    }
    fn eval_here<'a>(&'a self, slots: &'a [Value]) -> Eval<'a> {
        let mut ev = Eval::new(slots);
        ev.window = self.window;
        ev.hot = &self.hot;
        ev
    }
    /// The value a reference names, put where the expression being compiled will find it.
    fn slot(&self, seen: &Seen, id: &str, field: &str) -> Result<usize, String> {
        let (e, k) = find_field(id, field, &|id| self.index.get(id).copied(), &|e, f| self.rows[e].iter().position(|(k, _)| *k == f), &|e| self.rows[e].iter().map(|(k, _)| *k).collect())?;
        let mut slots = seen.0.borrow_mut();
        slots.push(self.rows[e][k].1.clone());
        Ok(slots.len() - 1)
    }
}

/// The values the references of one expression name, in the order they were met.
#[derive(Default)]
struct Seen(std::cell::RefCell<Vec<Value>>);

fn holds(v: Value) -> Res<bool> {
    if v.is_fault() {
        return Err(Reject::new("action_fault", format!("the condition produced {}", v.text())));
    }
    Ok(v.truthy())
}

/// What a behaviour would write, as (entity, value). `value` gives what an expression in it comes to.
fn run_into(b: &J, value: &dyn Fn(&J) -> Res<Value>, out: &mut Vec<(String, Value)>) -> Res<()> {
    let name = || b[1].as_str().unwrap_or("").to_string();
    match b[0].as_str() {
        Some("do") => {
            for step in b.as_array().into_iter().flatten().skip(1) {
                run_into(step, value, out)?;
            }
        }
        Some("if") => {
            let chosen = if holds(value(&b[1])?)? { b.get(2) } else { b.get(3) };
            if let Some(step) = chosen {
                run_into(step, value, out)?;
            }
        }
        Some("set") => {
            let v = value(&b[2])?;
            if v.is_fault() {
                return Err(Reject::new("action_fault", format!("the action produced {}", v.text())));
            }
            out.push((name(), v));
        }
        // a run asks the runner for work: the worker's request number goes up by one, with the prompt;
        // the runner outside the engine sees it, does the work and writes the members back
        Some("run") => {
            let w = name();
            let seq = match value(&json!(["@", format!("{w}.request"), "value"])) {
                Ok(Value::List(l)) => l.first().and_then(Value::num),
                _ => None,
            }.unwrap_or(0.0);
            let prompt = match b.get(2) {
                Some(p) => {
                    let v = value(p)?;
                    if v.is_fault() {
                        return Err(Reject::new("action_fault", format!("the prompt produced {}", v.text())));
                    }
                    v.text()
                }
                None => String::new(),
            };
            out.push((format!("{w}.request"), Value::list(vec![Value::Num(seq.trunc() + 1.0), Value::str(prompt)])));
            out.push((format!("{w}.status"), Value::str("queued")));
        }
        Some("stop") => out.push((format!("{}.status", name()), Value::str("stopping"))),
        Some("choose") => return Err(Reject::new("no_action", "choosing a folder or file is done by the person in the window")),
        _ => return Err(Reject::new("no_action", "navigation is performed by the viewer, not stored")),
    }
    Ok(())
}

/// Finds the entity and the position of the field a reference names. `at` gives an entity by its name, `has` the
/// position of a field in one, `all` the fields it has.
fn find_field(id: &str, field: &str, at: &dyn Fn(&str) -> Option<usize>, has: &dyn Fn(usize, &str) -> Option<usize>, all: &dyn Fn(usize) -> Vec<&'static str>) -> Result<(usize, usize), String> {
    let Some(e) = at(id) else { return Err(format!("reference to \"{id}\", which does not exist in this space")) };
    if let Some(k) = has(e, field) {
        return Ok((e, k));
    }
    // a part's member reads as if it were the part's field: ["@", "form", "value"] is the value of "form.value"
    let member = format!("{id}.{field}");
    match at(&member) {
        Some(m) => has(m, "value").map(|k| (m, k)).ok_or_else(|| format!("\"{id}\" has no field \"{field}\", but it has a member \"{member}\": read it as [\"@\", \"{member}\", \"value\"]")),
        None => Err(format!("\"{id}\" has no field \"{field}\" (it has: {})", all(e).join(", "))),
    }
}

fn hex_color(v: &Value) -> bool {
    matches!(v, Value::Str(s) if (s.len() == 7 || s.len() == 9) && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}

fn destinations(a: &J, out: &mut Vec<String>) {
    match a[0].as_str() {
        Some("go") => out.extend(a[1].as_str().map(str::to_string)),
        Some("do") => a.as_array().into_iter().flatten().skip(1).for_each(|s| destinations(s, out)),
        Some("if") => a.as_array().into_iter().flatten().skip(2).for_each(|s| destinations(s, out)),
        _ => {}
    }
}

/// Roles the engine checks; any other role is allowed and taken as a description.
pub const ROLES: &[(&str, &str)] = &[
    ("button", "something to press: it or a group around it has an action"),
    ("input", "a place to type: it or something inside it has edit"),
    ("list", "repeated records: it or a group inside it has each"),
    ("nav", "navigation: something inside it has an action that changes the screen or goes to a space"),
    ("menu", "a menu or popover: it has show, bound to a state that some action changes"),
];

/// What an action does, in plain words, for a person looking at a control.
pub fn describe_action(a: &J) -> String {
    let name = |j: &J| j.as_str().unwrap_or("?").to_string();
    let list_of = |e: &J| -> Option<String> {
        let op = e.get(0)?.as_str()?;
        let target = e.get(1).filter(|t| t.get(0) == Some(&json!("@"))).and_then(|t| t.get(1)).and_then(J::as_str)?;
        Some(match op {
            "append" | "insert" => format!("adds an item to {target}"),
            "remove" => format!("removes an item from {target}"),
            "put" => format!("changes an item of {target}"),
            "move" => format!("reorders {target}"),
            "filter" => format!("keeps some items of {target}"),
            _ => return None,
        })
    };
    match a.get(0).and_then(J::as_str) {
        Some("set") => {
            let target = name(&a[1]);
            let v = &a[2];
            match v {
                J::String(_) | J::Number(_) | J::Bool(_) => format!("sets {target} to {v}"),
                _ if list_of(v).is_some_and(|d| d.ends_with(&target)) => list_of(v).unwrap(),
                J::Array(x) if x.first() == Some(&json!("not")) => format!("switches {target} on or off"),
                J::Array(x) if x.first() == Some(&json!("typed")) || v.to_string().contains("[\"typed\"]") => format!("stores what is typed in {target}"),
                _ => format!("updates {target}"),
            }
        }
        Some("go") if a[1].is_string() => format!("opens the space {}", name(&a[1])),
        Some("go") => "opens the space its record names".to_string(),
        Some("run") => format!("runs the AI worker {}", name(&a[1])),
        Some("stop") => format!("stops the AI worker {}", name(&a[1])),
        Some("choose") => format!("asks the person to choose a {} for {}", name(&a[1]), name(&a[2])),
        Some("do") if a.as_array().is_some_and(|x| x.len() == 1) => "does nothing".into(),
        Some("do") => a.as_array().unwrap()[1..].iter().map(describe_action).collect::<Vec<_>>().join(", then "),
        Some("if") => {
            let then = describe_action(&a[2]);
            match a.get(3) {
                Some(other) => format!("when a condition holds {then}; otherwise {}", describe_action(other)),
                None => format!("when a condition holds, {then}"),
            }
        }
        _ => "does something the engine does not know how to say".into(),
    }
}

/// What a part is, in plain words: its role or kind, and what pressing or typing does.
pub fn describe_part(nodes: &Map<String, J>, id: &str) -> String {
    let Some(n) = nodes.get(id) else { return String::new() };
    let what = n["role"].as_str().map(str::to_string).unwrap_or_else(|| n["kind"].as_str().unwrap_or("thing").to_string());
    // the action may sit on a group around it: a click reaches the nearest one
    let mut at = Some(id.to_string());
    let mut does = None;
    for _ in 0..64 {
        let Some(i) = at else { break };
        let Some(m) = nodes.get(&i) else { break };
        if let Some(a) = m.get("action").filter(|a| a.is_array()) {
            does = Some(if i == id { describe_action(a) } else { format!("{} (through {i})", describe_action(a)) });
            break;
        }
        at = m["in"].as_str().map(str::to_string);
    }
    let typing = match &n["edit"] {
        J::String(t) => Some(format!("typing changes {t}")),
        J::Array(a) => Some(format!("typing: {}", describe_action(&J::Array(a.clone())))),
        _ => None,
    };
    match (does, typing) {
        (Some(d), _) => format!("{what}: {d}"),
        (None, Some(t)) => format!("{what}: {t}"),
        (None, None) => format!("{what}: does nothing when pressed"),
    }
}

/// A library function must compile on its own: parameters only, no entity references.
fn check_function(name: &str, entry: &J, library: &Map<String, J>) -> Res<()> {
    if let Some(wat) = entry["wat"].as_str() {
        let arity = entry["params"].as_array().map_or(0, Vec::len);
        return native::check(wat, arity).map_err(|m| Reject::new("invalid_expression", m).at(format!("library/{name}.wat")).hint("a native function is a WebAssembly text module that exports (func (export \"f\") (param f64 ...) (result f64) ...) and imports nothing"));
    }
    let no_refs = |_: &str, _: &str| Err("a function cannot reference entities; pass values as parameters".to_string());
    let mut c = Compiler::new(&no_refs, library);
    c.scope = entry["params"].as_array().map(|p| p.iter().filter_map(J::as_str).map(str::to_string).collect()).unwrap_or_default();
    c.expanding.push(name.to_string());
    c.compile(&entry["body"], 0).map(|_| ()).map_err(|m| Reject::new("invalid_expression", m).at(format!("library/{name}.body")))
}

/// Calls a library function with literal arguments. None if it does not exist or does not compile.
pub fn call_function(library: &Map<String, J>, name: &str, args: &[J]) -> Option<Value> {
    if library.get(name)?["type"] != "function" {
        return None;
    }
    let none = |_: &str, _: &str| Err("no entities here".to_string());
    let mut call = vec![J::String(name.to_string())];
    call.extend(args.iter().cloned());
    let e = Compiler::new(&none, library).compile(&J::Array(call), 0).ok()?;
    Some(Eval::new(&[]).eval(&e))
}

/// Compiles, orders, evaluates and validates one space, with text sizes estimated. `time` is the clock value for `["time"]`.
pub fn project(nodes: &Map<String, J>, library: &Map<String, J>, time: f64) -> Res<Projection> {
    project_as(nodes, library, time, &layout::Estimate, &Ambient::default(), true)
}

/// As `project`, laying out with real text measurement from whoever is about to draw.
pub fn project_with(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, measure: &dyn layout::Measure) -> Res<Projection> {
    project_in(nodes, library, time, measure, &Ambient::default())
}

/// As `project_with`, for a viewer: with its window size, and where its pointer and keyboard are.
pub fn project_in(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, measure: &dyn layout::Measure, amb: &Ambient) -> Res<Projection> {
    project_as(nodes, library, time, measure, amb, false)
}

/// A projection for running a behaviour or re-checking after one: templates without items are not probed,
/// since a behaviour only writes values and cannot change how a template is written.
fn project_quick(nodes: &Map<String, J>, library: &Map<String, J>) -> Res<Projection> {
    project_as(nodes, library, 0.0, &layout::Estimate, &Ambient::default(), false)
}

/// `check`: also check repeated groups that have no items yet (see `each::unroll`). `project`, which every
/// commit goes through, asks for it; drawing does not.
fn project_as(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, measure: &dyn layout::Measure, amb: &Ambient, check: bool) -> Res<Projection> {
    if let Some(p) = live::project(nodes, library, time, measure, amb, check) {
        return Ok(p);
    }
    project_whole(nodes, library, time, measure, amb, check)
}

/// Works a space out from nothing: every copy of every repeated group is written out and compiled. Slow and plain.
/// It is what the incremental engine (`live`) is checked against, and what answers when that one cannot.
pub fn project_whole(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, measure: &dyn layout::Measure, amb: &Ambient, check: bool) -> Res<Projection> {
    match each::unroll(nodes, library, time, check)? {
        Some(unrolled) => project_flat(&unrolled, library, time, measure, amb),
        None => project_flat(nodes, library, time, measure, amb),
    }
}

/// Per entity, which of hover (1), pressed (2) and focus (4) hold: the entity named and every group around it,
/// and everything inside the control it belongs to (the nearest of them with an action, edit or drag), so the
/// label of a hovered button reads hovered too.
fn hot_marks(parent: &[Option<usize>], index: &Index, amb: &Ambient, edits: &dyn Fn(usize) -> bool, acts: &dyn Fn(usize) -> bool) -> Vec<u8> {
    let n = parent.len();
    let mut hot = vec![0u8; n];
    for (bit, who) in [(1u8, &amb.hover), (2, &amb.pressed), (4, &amb.focus)] {
        let Some(&h) = who.as_ref().and_then(|w| index.get(w)) else { continue };
        let mut chain = vec![];
        let mut at = Some(h);
        while let Some(i) = at.filter(|_| chain.len() < 66) {
            chain.push(i);
            at = parent[i];
        }
        chain.iter().for_each(|&i| hot[i] |= bit);
        // an input box: a group holding one editable text reads focus throughout while that text is typed
        // into, so its placeholder and icons can answer to it
        if bit == 4 {
            if let Some(g) = parent[h].filter(|&g| (0..n).filter(|&e| parent[e] == Some(g) && edits(e)).count() == 1) {
                (0..n).filter(|&e| parent[e] == Some(g)).for_each(|e| hot[e] |= bit);
            }
        }
        if let Some(&control) = chain.iter().find(|&&i| acts(i)) {
            for e in 0..n {
                let mut at = Some(e);
                for _ in 0..66 {
                    let Some(i) = at else { break };
                    if i == control {
                        hot[e] |= bit;
                        break;
                    }
                    at = parent[i];
                }
            }
        }
    }
    hot
}

/// One space with no repetition left in it.
pub(crate) fn project_flat(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, measure: &dyn layout::Measure, amb: &Ambient) -> Res<Projection> {
    if nodes.len() > MAX_ENTITIES {
        return Err(Reject::new("limit", format!("a space holds at most {MAX_ENTITIES} entities")));
    }
    // pass 1: shape checks and slot numbering
    let mut index = Index::with_capacity_and_hasher(nodes.len(), Default::default());
    let mut slot_of: Vec<Vec<(&'static str, usize)>> = Vec::with_capacity(nodes.len());
    let mut sources: Vec<(usize, &str, &J)> = vec![];
    for (e, (id, node)) in nodes.iter().enumerate() {
        if !is_ident(id) {
            return Err(Reject::new("invalid_identifier", format!("\"{id}\" is not a valid id")).hint("start with a letter; then letters, digits, _ . - ; at most 64 characters"));
        }
        let fields = node.as_object().ok_or_else(|| Reject::new("invalid_entity", "an entity is an object of fields").at(id.as_str()))?;
        match fields.get("kind").and_then(J::as_str) {
            Some(k) if KINDS.iter().any(|x| x.0 == k) => {}
            other => {
                return Err(Reject::new("unknown_kind", format!("kind is {}", other.map_or("missing".to_string(), |k| format!("\"{k}\""))))
                    .at(format!("{id}.kind"))
                    .hint(format!("kinds: {}", KINDS.iter().map(|k| k.0).collect::<Vec<_>>().join(", "))));
            }
        }
        let mut mine = vec![];
        for (k, v) in fields {
            let Some(&field) = FIELDS.iter().find(|f| **f == k.as_str()) else {
                return Err(Reject::new("unknown_field", format!("\"{k}\" is not a field")).at(format!("{id}.{k}")).hint(format!("fields: {}", FIELDS.join(", "))));
            };
            // `edit` is either the name of a state, or a behaviour that says what to do with what was typed
            let edit_behaviour = k == "edit" && v.is_array();
            // a shape is a literal contract, never an expression
            if edit_behaviour || k == "shape" || k == "returns" {
                continue;
            }
            if NAMING.contains(&k.as_str()) && !v.as_str().is_some_and(is_ident) {
                return Err(Reject::new("invalid_value", format!("{k} must be the literal name of an existing thing, got {v}")).at(format!("{id}.{k}")));
            }
            if !BEHAVIOUR.contains(&k.as_str()) {
                mine.push((field, sources.len()));
                sources.push((e, k.as_str(), v));
            }
        }
        index.insert(id.clone(), e);
        slot_of.push(mine);
    }
    let ids: Vec<String> = nodes.keys().cloned().collect();
    let name_of = |slot: usize| format!("{}.{}", ids[sources[slot].0], sources[slot].1);

    // pass 2: compile, collecting dependencies
    let res = |id: &str, field: &str| find_field(id, field, &|id| index.get(id).copied(), &|e, f| slot_of[e].iter().position(|(k, _)| *k == f), &|e| slot_of[e].iter().map(|(k, _)| *k).collect()).map(|(e, k)| slot_of[e][k].1);
    let mut exprs = Vec::with_capacity(sources.len());
    let mut deps: Vec<Vec<usize>> = Vec::with_capacity(sources.len());
    let (mut uses_time, mut uses_pointer, mut uses_window) = (false, false, false);
    for (slot, (owner, _, src)) in sources.iter().enumerate() {
        let mut c = Compiler::new(&res, library);
        c.entity = *owner;
        // a colour given by a theme colour's name ("blue") means that theme colour: nothing else has that name
        let named = match (sources[slot].1, src) {
            ("color" | "fill", J::String(n)) if !n.starts_with('#') && library.get(n.as_str()).is_some_and(|f| f["type"] == "function" && f["params"].as_array().is_none_or(|p| p.is_empty())) => Some(json!([n])),
            _ => None,
        };
        exprs.push(c.compile(named.as_ref().unwrap_or(src), 0).map_err(|m| Reject::new("invalid_expression", m).at(name_of(slot)))?);
        uses_time |= c.uses_time;
        uses_pointer |= c.uses_pointer;
        uses_window |= c.uses_window;
        c.refs.sort_unstable();
        c.refs.dedup();
        deps.push(c.refs);
    }

    // pass 3: dependency order (Kahn); leftovers are on or behind a cycle
    let n = sources.len();
    let mut indeg: Vec<u32> = deps.iter().map(|d| d.len() as u32).collect();
    let mut rdeps: Vec<Vec<usize>> = vec![vec![]; n];
    for (i, d) in deps.iter().enumerate() {
        for &j in d {
            rdeps[j].push(i);
        }
    }
    let mut order: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut head = 0;
    while head < order.len() {
        let i = order[head];
        head += 1;
        for &r in &rdeps[i] {
            indeg[r] -= 1;
            if indeg[r] == 0 {
                order.push(r);
            }
        }
    }
    if order.len() != n {
        let stuck: Vec<String> = (0..n).filter(|&i| indeg[i] > 0).take(8).map(name_of).collect();
        return Err(Reject::new("cycle", format!("these fields depend on each other in a loop: {}", stuck.join(", "))).at(stuck[0].clone()));
    }

    // pass 4: evaluate
    let hot = if uses_pointer && (amb.hover.is_some() || amb.pressed.is_some() || amb.focus.is_some()) {
        let list: Vec<&Map<String, J>> = nodes.values().filter_map(J::as_object).collect();
        let parent: Vec<Option<usize>> = nodes.values().map(|n| n["in"].as_str().and_then(|g| index.get(g).copied())).collect();
        let has = |i: usize, k: &str| list[i].contains_key(k);
        hot_marks(&parent, &index, amb, &|i| has(i, "edit"), &|i| has(i, "action") || has(i, "edit") || has(i, "drag"))
    } else { vec![] };
    let mut slots = vec![Value::Num(0.0); n];
    for &i in &order {
        let mut ev = Eval::new(&slots);
        ev.time = time;
        ev.window = amb.window;
        ev.hot = &hot;
        let v = ev.eval(&exprs[i]);
        slots[i] = v;
    }

    // pass 5: rows, faults, validation of resolved values
    let mut rows = Vec::with_capacity(ids.len());
    let mut faults = vec![];
    for (e, mine) in slot_of.iter().enumerate() {
        let row: Vec<(&'static str, Value)> = mine.iter().map(|(k, s)| (*k, slots[*s].clone())).collect();
        let id = &ids[e];
        let kind = match row.iter().find(|(k, _)| *k == "kind") {
            Some((_, Value::Str(s))) => s.to_string(),
            _ => String::new(),
        };
        for (k, v) in &row {
            if let Value::Fault(m) = v {
                faults.push(FaultNote { at: format!("{id}.{k}"), message: m.to_string() });
                continue;
            }
            check_value(id, &kind, k, v)?;
        }
        rows.push(Arc::new(row));
    }

    // pass 6: structure — containment, relationships, behaviour
    let kind_of = |id: &str| nodes.get(id).and_then(|n| n.get("kind")).and_then(J::as_str).unwrap_or("");
    let look = |id: &str| nodes.get(id).map(|n| (n.get("value").is_some(), n["kind"] == "worker"));
    let all = Around { look: &look, res: &res, library, repeat: &[] };
    let mut parent = vec![None; ids.len()];
    let mut acts = Vec::with_capacity(ids.len());
    for (e, (id, node)) in nodes.iter().enumerate() {
        let named = |k: &str| node.get(k).and_then(J::as_str);
        if let Some(g) = named("in") {
            if kind_of(g) != "group" {
                return Err(Reject::new("unknown_entity", format!("`in` names \"{g}\", which is not a group in this space")).at(format!("{id}.in")));
            }
            parent[e] = index.get(g).copied();
        }
        if kind_of(id) == "link" {
            for end in ["from", "to"] {
                match named(end) {
                    Some(t) if nodes.contains_key(t) && kind_of(t) != "link" => {}
                    other => return Err(Reject::new("unknown_entity", format!("a link needs `{end}` naming a non-link entity in this space, got {}", other.unwrap_or("nothing"))).at(format!("{id}.{end}"))),
                }
            }
        }
        if kind_of(id) == "worker" {
            if let Some(t) = named("into") {
                if !nodes.get(t).is_some_and(|n| n.get("value").is_some()) {
                    return Err(Reject::new("unknown_entity", format!("`into` names \"{t}\", which must exist and have a value field")).at(format!("{id}.into")));
                }
            }
            if let Some(s) = node.get("returns") {
                shape::check(s).map_err(|m| Reject::new("invalid_value", m).at(format!("{id}.returns")))?;
            }
            if node.get("mode").and_then(J::as_str) == Some("folder") && node.get("folder").is_none() {
                return Err(Reject::new("invalid_value", "a folder worker needs `folder`, the path it works in (an expression reading a state is fine)").at(format!("{id}.folder")));
            }
            if node.get("mode").and_then(J::as_str) == Some("build") && node.get("target").is_none() {
                return Err(Reject::new("invalid_value", "a build worker needs `target`, the space it builds").at(format!("{id}.target")));
            }
        }
        if let Some(a) = named("over") {
            if kind_of(id) != "group" {
                return Err(Reject::new("invalid_value", "only a group can float over another part").at(format!("{id}.over")));
            }
            if !nodes.contains_key(a) || a == id || matches!(kind_of(a), "state" | "worker" | "link") {
                return Err(Reject::new("unknown_entity", format!("`over` names \"{a}\", which must be a visible part of this space")).at(format!("{id}.over")));
            }
        }
        if kind_of(id) == "icon" && node.get("name").is_none() {
            return Err(Reject::new("invalid_value", "an icon needs `name`").at(format!("{id}.name")).hint(format!("for example {}", icons::suggest(""))));
        }
        if kind_of(id) == "image" && (node.get("w").is_none() || node.get("h").is_none()) {
            return Err(Reject::new("invalid_value", "an image needs `w` and `h`: the box it fills").at(format!("{id}.w")));
        }
        if kind_of(id) == "portal" && named("space").is_none() {
            return Err(Reject::new("invalid_value", "a portal needs `space`").at(format!("{id}.space")));
        }
        if let Some(t) = named("edit") {
            if !nodes.get(t).is_some_and(|n| n.get("value").is_some()) {
                return Err(Reject::new("unknown_entity", format!("`edit` names \"{t}\", which must exist and have a value field")).at(format!("{id}.edit")));
            }
        }
        for (field, pointer_ok) in [("action", false), ("drag", true), ("tick", true)] {
            if let Some(a) = node.get(field) {
                check_behaviour(a, &all, pointer_ok, field == "action", false).map_err(|r| r.at(format!("{id}.{field}")))?;
            }
        }
        if let Some(n) = node.get("shared") {
            if !n.as_str().is_some_and(is_ident) || kind_of(id) != "state" {
                return Err(Reject::new("invalid_value", "shared is a short name on a state, such as \"customers\"").at(format!("{id}.shared")));
            }
        }
        if let Some(s) = node.get("shape") {
            shape::check(s).map_err(|m| Reject::new("invalid_value", m).at(format!("{id}.shape")))?;
            if node.get("value").is_none() {
                return Err(Reject::new("invalid_value", "a shape describes a value; this entity has none").at(format!("{id}.shape")));
            }
            match rows[e].iter().find(|(k, _)| *k == "value").map(|(_, v)| v) {
                Some(v) if !v.is_fault() => {
                    if let Err(m) = shape::fits(v, s) {
                        faults.push(FaultNote { at: format!("{id}.value"), message: format!("{CONTRACT}{m}") });
                    }
                }
                _ => {}
            }
        }
        if let Some(a) = node.get("edit").filter(|a| a.is_array()) {
            check_behaviour(a, &all, false, false, true).map_err(|r| r.at(format!("{id}.edit")))?;
        }
        acts.push(node.get("action").is_some());
    }
    for start in 0..ids.len() {
        let (mut up, mut steps) = (parent[start], 0);
        while let Some(g) = up {
            steps += 1;
            if g == start || steps > 64 {
                return Err(Reject::new("cycle", "groups contain each other in a loop, or nest deeper than 64").at(format!("{}.in", ids[start])));
            }
            up = parent[g];
        }
    }
    let n = ids.len();
    let edits = nodes.values().map(|n| n.get("edit").is_some()).collect();
    let frame = Arc::new(Frame::new(&parent, &rows, acts, Made::Nodes(nodes.clone())));
    let mut p = Projection { ids: Arc::new(ids), rows, faults, parent: Arc::new(parent), layout: vec![None; n], wrap: vec![None; n], edits: Arc::new(edits), fit: vec![1.0; n], most: vec![0; n], uses_time, uses_pointer, uses_window, window: amb.window, hot: Arc::new(hot), index: Arc::new(index), offsets: HashMap::new(), frame };
    let kept = layout::arrange(&p, measure);
    (p.layout, p.wrap, p.fit, p.most) = (kept.out, kept.wrap, kept.fit, kept.most);
    settle(&mut p);
    Ok(p)
}

/// What can only be placed once everything else is: groups that open at their end, and popovers.
fn settle(p: &mut Projection) {
    let frame = p.frame.clone();
    // a group that scrolls from its end ("scroll": "end") opens at its newest content; the viewer may override
    for e in frame.scrolling.iter().map(|&e| e as usize) {
        if p.scrolls_from_end(e) && !p.hidden(e) {
            let room = p.content_height(e) - p.geom(e).3;
            if room > 0.0 {
                p.offsets.insert(e, room);
            }
        }
    }
    // popovers: beside their anchor, kept inside the window, in the order declared (one may float over another)
    for e in frame.floating.iter().map(|&e| e as usize) {
        if !p.floats(e) || p.hidden(e) {
            continue;
        }
        let Some(a) = p.text(e, "over").and_then(|a| p.index.get(&a).copied()) else { continue };
        let Some(b) = p.bounds(a).or_else(|| p.centre_of(&p.ids[a].clone()).map(|c| [c.0, c.1, c.0, c.1])) else { continue };
        let [_, _, w, h] = p.layout[e].unwrap_or([0.0, 0.0, p.num(e, "w", 0.0), p.num(e, "h", 0.0)]);
        let gap = 6.0;
        // a menu under or over its button is at least as wide as the button, and its rows reach across it
        let side = p.text(e, "side");
        let wide = b[2] - b[0];
        let (w, grew) = if matches!(side.as_deref(), None | Some("below") | Some("above")) && wide > w && p.text(e, "layout").as_deref() == Some("column") { (wide, wide - w) } else { (w, 0.0) };
        if grew > 0.0 {
            for c in p.members(e).collect::<Vec<_>>() {
                if let Some(r) = p.layout[c].as_mut() {
                    r[2] += grew;
                }
            }
        }
        let (x, y) = match side.as_deref() {
            Some("above") => (b[0], b[1] - h - gap),
            Some("left") => (b[0] - w - gap, b[1]),
            Some("right") => (b[2] + gap, b[1]),
            _ => (b[0], b[3] + gap),
        };
        let (x, y) = (x + p.num(e, "x", 0.0), y + p.num(e, "y", 0.0));
        let x = x.min(p.window[0] - w).max(0.0);
        let y = y.min(p.window[1] - h).max(0.0);
        p.layout[e] = Some([x, y, w, h]);
    }
}

/// Whether a value may stand in a field: a colour must be a colour, a size a number within reason.
fn check_value(id: &str, kind: &str, k: &str, v: &Value) -> Res<()> {
    let at = || format!("{id}.{k}");
    let bad = |what: &str| Err(Reject::new("invalid_value", format!("{k} {what}, got {}", v.to_json())).at(at()));
    match k {
        "font" if !matches!(v, Value::Str(s) if matches!(&**s, "sans" | "mono" | "serif")) => return bad("must be \"sans\", \"serif\" or \"mono\""),
        "spacing" if !matches!(v, Value::Num(n) if (-4.0..=40.0).contains(n)) => return bad("is the extra pixels between letters, from -4 to 40"),
        "align" if !matches!(v, Value::Str(s) if ["left", "center", "right", "start", "end", "stretch"].contains(&&**s)) => return bad("must be left, center or right for text; start, center, end or stretch for a layout"),
        "layout" if !matches!(v, Value::Str(s) if ["row", "column", "grid"].contains(&&**s)) => return bad("must be \"row\", \"column\" or \"grid\""),
        "justify" if !matches!(v, Value::Str(s) if ["start", "center", "end", "between"].contains(&&**s)) => return bad("must be start, center, end or between"),
        "x" | "y" | "w" | "h" | "size" | "width" | "opacity" | "scale" | "radius" | "weight" | "gap" | "pad" | "cols" | "grow" | "angle" | "shadow" | "dash" | "baseline" => {
            let Some(x) = v.num() else { return bad("must be a number") };
            match k {
                "size" if !(1.0..=160.0).contains(&x) => return bad("must be between 1 and 160"),
                "width" if !(x > 0.0 && x <= 32.0) => return bad("must be above 0 and at most 32"),
                "opacity" if !(0.0..=1.0).contains(&x) => return bad("must be between 0 and 1"),
                "weight" if !(100.0..=900.0).contains(&x) => return bad("must be between 100 and 900"),
                "radius" | "gap" | "pad" | "grow" | "shadow" | "dash" if x < 0.0 => return bad("must not be negative"),
                "cols" if !(1.0..=64.0).contains(&x) => return bad("must be between 1 and 64"),
                "scale" if !(x > 0.0 && x <= 1000.0) => return bad("must be above 0 and at most 1000"),
                "w" | "h" if x < 0.0 && (kind == "rect" || kind == "ellipse" || kind == "portal" || kind == "group" || kind == "image") => return bad("must not be negative for this kind"),
                _ => {}
            }
        }
        "color" | "fill" if !hex_color(v) => return bad("must be hex such as \"#81e5c3\", optionally with two more digits of alpha"),
        "name" if kind == "icon" && !matches!(v, Value::Str(s) if icons::get(s).is_some()) => {
            return Err(Reject::new("invalid_value", format!("there is no icon {}", v.to_json())).at(at()).hint(format!("icons include {}; `discover` lists all of them", icons::suggest(&v.text()))));
        }
        "fit" if !matches!(v, Value::Str(s) if ["cover", "contain", "fill"].contains(&&**s)) => return bad("must be \"cover\", \"contain\" or \"fill\""),
        "side" if !matches!(v, Value::Str(s) if ["below", "above", "left", "right"].contains(&&**s)) => return bad("must be below, above, left or right"),
        "keys" if !matches!(v, Value::Str(s) if keys_ok(s)) => return bad("must be a key such as \"cmd+k\", \"shift+enter\", \"escape\" or \"/\""),
        "closed" | "smooth" | "append" if !matches!(v, Value::Bool(_)) => return bad("must be true or false"),
        "harness" if !matches!(v, Value::Str(s) if ["codex", "claude", "any"].contains(&&**s)) => return bad("must be \"codex\", \"claude\" or \"any\""),
        "mode" if !matches!(v, Value::Str(s) if ["answer", "build", "folder"].contains(&&**s)) => return bad("must be \"answer\", \"build\" or \"folder\""),
        "thread" if !matches!(v, Value::Str(s) if ["keep", "fresh"].contains(&&**s)) => return bad("must be \"keep\" or \"fresh\""),
        "folder" if !matches!(v, Value::Str(s) if s.is_empty() || s.starts_with('/') || s.starts_with('~')) => return bad("must be an absolute path to a folder, or empty until one is chosen"),
        "timeout" if !matches!(v, Value::Num(x) if (10.0..=3600.0).contains(x)) => return bad("must be a number of seconds from 10 to 3600"),
        "target" if !matches!(v, Value::Str(s) if is_ident(s)) => return bad("must name a space"),
        "shade" if !matches!(v, Value::List(l) if (2..=8).contains(&l.len()) && l.iter().all(hex_color)) => return bad("must be a list of two to eight colours"),
        "each" if !matches!(v, Value::List(_)) => return bad("must be a list; the group's members are repeated once per item"),
        "points" => {
            let ok = matches!(v, Value::List(l) if l.len() <= expr::MAX_LIST && l.iter().all(|p| matches!(p, Value::List(xy) if xy.len() == 2 && xy.iter().all(|c| c.num().is_some()))));
            if !ok {
                return Err(Reject::new("invalid_value", "points must be a list of [x, y] number pairs").at(at()).hint("for example [\"map\", [\"range\", 0, 90], \"i\", [\"list\", x, y]]"));
            }
        }
        _ => {}
    }
    Ok(())
}

/// What a behaviour is checked against: the entities it may name and the expressions it may use.
struct Around<'a> {
    /// Of a named entity: whether it has a value, and whether it is a worker.
    look: &'a dyn Fn(&str) -> Option<(bool, bool)>,
    res: &'a dyn Fn(&str, &str) -> Result<usize, String>,
    library: &'a Map<String, J>,
    /// The repeated groups it is in, outermost first (see `Compiler::repeat`).
    repeat: &'a [(String, usize)],
}

fn check_behaviour(a: &J, all: &Around, pointer_ok: bool, go_ok: bool, typed_ok: bool) -> Res<()> {
    let compiles = |j: &J, pointer_ok: bool, typed_ok: bool| {
        let mut c = Compiler::new(all.res, all.library);
        c.pointer_ok = pointer_ok;
        c.typed_ok = typed_ok;
        c.repeat = all.repeat;
        c.compile(j, 0).map(|_| ()).map_err(|m| Reject::new("invalid_expression", m))
    };
    let bad = |m: &str| Reject::new("invalid_action", m).hint("[\"set\", \"entity\", expression] stores the result in that entity's value; [\"go\", \"space\"] navigates; [\"do\", action, action...] runs several; [\"if\", condition, action, otherwise] chooses; [\"run\", \"worker\", prompt] starts a worker; [\"stop\", \"worker\"] stops it");
    let items = a.as_array().filter(|i| !i.is_empty()).ok_or_else(|| bad("a behaviour is a non-empty list"))?;
    match items[0].as_str() {
        Some("set") => {
            let target = items.get(1).and_then(J::as_str).filter(|_| items.len() == 3).ok_or_else(|| bad("set needs a target entity and an expression"))?;
            if !(all.look)(target).is_some_and(|t| t.0) {
                return Err(bad(&format!("the target \"{target}\" must exist and have a value field")));
            }
            compiles(&items[2], pointer_ok, typed_ok)
        }
        Some("go") if go_ok => {
            if items.len() != 2 || items[1].as_str().is_some_and(|s| !is_ident(s)) {
                return Err(bad("go needs one space name"));
            }
            // a name, or an expression that gives one (a row of a directory opens the space its record names)
            if items[1].is_string() {
                return Ok(());
            }
            compiles(&items[1], false, false)
        }
        // the window asks the person to pick a folder or file and stores its path in a state
        Some("choose") if go_ok => {
            let target = items.get(2).and_then(J::as_str).filter(|_| items.len() == 3 && matches!(items[1].as_str(), Some("folder" | "file"))).ok_or_else(|| bad("choose is [\"choose\", \"folder\" or \"file\", \"state\"]"))?;
            if !(all.look)(target).is_some_and(|t| t.0) {
                return Err(bad(&format!("the target \"{target}\" must exist and have a value field")));
            }
            Ok(())
        }
        Some(w @ ("run" | "stop")) => {
            let ok_len = if w == "run" { (2..=3).contains(&items.len()) } else { items.len() == 2 };
            let target = items.get(1).and_then(J::as_str).filter(|_| ok_len).ok_or_else(|| bad(if w == "run" { "run needs a worker and optionally a prompt: [\"run\", \"worker\", expression]" } else { "stop needs a worker: [\"stop\", \"worker\"]" }))?;
            if !(all.look)(target).is_some_and(|t| t.1) {
                return Err(bad(&format!("\"{target}\" must be a worker in this space")));
            }
            if let Some(e) = items.get(2) {
                compiles(e, pointer_ok, typed_ok)?;
            }
            Ok(())
        }
        // an empty do does nothing: handy as the otherwise of an if
        Some("do") if items.len() == 1 => Ok(()),
        Some("do") if items.len() <= 65 => items[1..].iter().try_for_each(|s| check_behaviour(s, all, pointer_ok, go_ok, typed_ok)),
        Some("if") if (3..=4).contains(&items.len()) => {
            compiles(&items[1], pointer_ok, typed_ok)?;
            items[2..].iter().try_for_each(|s| check_behaviour(s, all, pointer_ok, go_ok, typed_ok))
        }
        Some("if") => Err(bad("an action if is [\"if\", condition, action] or [\"if\", condition, action, otherwise]")),
        other => Err(bad(&format!("unknown action {}", other.map_or("(not a name)".to_string(), |o| format!("\"{o}\""))))),
    }
}

/// Rewrites every entity name inside a field value: references, behaviour targets.
fn rename(j: &J, f: &dyn Fn(&str) -> String) -> J {
    match j {
        J::Array(a) if a.len() == 3 && (a[0] == "@" || a[0] == "set" || a[0] == "run") && a[1].is_string() => {
            json!([a[0], f(a[1].as_str().unwrap()), rename(&a[2], f)])
        }
        J::Array(a) if a.len() == 2 && (a[0] == "run" || a[0] == "stop") && a[1].is_string() => json!([a[0], f(a[1].as_str().unwrap())]),
        // the current item of a named repeated group
        J::Array(a) if a.len() == 2 && (a[0] == "item" || a[0] == "index") && a[1].is_string() => json!([a[0], f(a[1].as_str().unwrap())]),
        J::Array(a) => J::Array(a.iter().map(|x| rename(x, f)).collect()),
        other => other.clone(),
    }
}
fn rename_node(node: &J, f: &dyn Fn(&str) -> String) -> J {
    J::Object(node.as_object().into_iter().flatten().map(|(k, v)| {
        let nv = if ["in", "from", "to", "edit", "into", "over"].contains(&k.as_str()) { v.as_str().map_or_else(|| rename(v, f), |s| json!(f(s))) } else if k == "space" || k == "of" || k == "kind" { v.clone() } else { rename(v, f) };
        (k.clone(), nv)
    }).collect())
}
fn names_in(j: &J, out: &mut Vec<String>) {
    match j {
        J::Array(a) if a.len() == 3 && (a[0] == "@" || a[0] == "set" || a[0] == "run") && a[1].is_string() => {
            out.push(a[1].as_str().unwrap().to_string());
            names_in(&a[2], out);
        }
        J::Array(a) if a.len() == 2 && (a[0] == "run" || a[0] == "stop") && a[1].is_string() => out.push(a[1].as_str().unwrap().to_string()),
        J::Array(a) => a.iter().for_each(|x| names_in(x, out)),
        _ => {}
    }
}

fn text<'a>(op: &'a J, key: &str) -> Res<&'a str> {
    op.get(key).and_then(J::as_str).ok_or_else(|| Reject::new("malformed_operation", format!("this operation needs a text \"{key}\"")))
}
fn ident<'a>(op: &'a J, key: &str) -> Res<&'a str> {
    let s = text(op, key)?;
    if is_ident(s) { Ok(s) } else { Err(Reject::new("invalid_identifier", format!("\"{s}\" is not a valid {key}")).hint("start with a letter; then letters, digits, _ . - ; at most 64 characters")) }
}

pub const OPERATIONS: &[(&str, &str, &str)] = &[
    ("space", "space", "create an empty space"),
    ("remove", "space", "remove a whole space and everything in it; the Observatory (origin) cannot be removed"),
    ("create", "space id node", "add an entity; node is an object of fields including kind"),
    ("patch", "space id fields", "merge fields into an entity; a null value removes that field"),
    ("delete", "space id", "remove an entity"),
    ("activate", "space id", "run the entity's set action, as a click would"),
    ("delete", "space id tree", "with tree true, remove a group and everything inside it"),
    ("activate", "space id pointer", "with pointer [x, y] in the entity's own coordinates, run its drag behaviour instead"),
    ("activate", "space id tick", "with tick SECONDS, run its tick behaviour once as if that much time had passed"),
    ("activate", "space id typed", "with typed TEXT, run its edit behaviour as if the person had typed that"),
    ("register", "space name description", "snapshot a whole space as a capability; the same name again makes a new version"),
    ("register", "space id name description params", "register the group `id` and its contents as a reusable part; params lists the state entities inside it that an instance may set"),
    ("use", "space name", "instantiate a space capability as a new space"),
    ("use", "space name id x y args fields", "place a part into an existing space as group `id`; args sets its params to literals or expressions; fields sets fields of the new group itself, such as in, w or grow"),
    ("define", "name description params body tests", "add a pure function to the vocabulary, callable as [\"name\", args...]; tests is a list of {args, expect} that must pass"),
    ("define", "name description params wat tests", "the same, written as a WebAssembly text module exporting f over f64 numbers, for loops and numeric work; sandboxed, no imports"),
    ("restore", "revision", "make an earlier revision current; must be the only operation in its batch"),
    ("adopt", "library", "add capabilities to the library exactly as given ({name: entry}); a name already there is replaced only when the given entry has a higher version. For bringing an older world up to the engine's current starter library"),
];

/// Applies one operation to a world in place. The caller validates afterwards.
pub fn apply_op(w: &mut World, op: &J) -> Res<()> {
    let kind = text(op, "op")?;
    match kind {
        "remove" => {
            // this takes a whole space away: an operation that names an entity meant `delete`
            if op.get("id").is_some() {
                return Err(Reject::new("malformed_operation", "remove takes a whole space away and names no entity").hint("to take out one entity use {\"op\": \"delete\", \"space\": S, \"id\": ID, \"tree\": true}"));
            }
            let name = ident(op, "space")?;
            if name == "origin" {
                return Err(Reject::new("invalid_value", "the Observatory cannot be removed"));
            }
            if w.spaces.shift_remove(name).is_none() {
                return Err(Reject::new("unknown_space", format!("there is no space \"{name}\"")));
            }
        }
        "space" => {
            let name = ident(op, "space")?;
            if w.spaces.contains_key(name) {
                return Err(Reject::new("exists", format!("the space \"{name}\" already exists")));
            }
            w.spaces.insert(name.into(), json!({}));
        }
        "use" => {
            let (space, from) = (ident(op, "space")?, text(op, "name")?);
            let entry = w.library.get(from).cloned().ok_or_else(|| {
                Reject::new("unknown_capability", format!("no capability named \"{from}\"")).hint(format!("registered: {}", w.library.keys().cloned().collect::<Vec<_>>().join(", ")))
            })?;
            if entry["type"] == "function" {
                return Err(Reject::new("unknown_capability", format!("\"{from}\" is a function; call it in an expression as [\"{from}\", ...]")));
            }
            if entry["type"] == "part" {
                let id = ident(op, "id").map_err(|r| r.hint("placing a part needs an id for the new group"))?;
                let version = entry["version"].as_u64().unwrap_or(1);
                let params: Vec<&str> = entry["params"].as_array().into_iter().flatten().filter_map(J::as_str).collect();
                let nodes = w.space_mut(space)?;
                let fresh = |k: &str| format!("{id}.{k}");
                // the part's own group fields may refer to its members: point them at this instance's copies
                let mut group = entry.get("root").filter(|r| r.is_object()).map(|r| rename_node(r, &fresh)).unwrap_or_else(|| json!({}));
                group["kind"] = json!("group");
                group["x"] = op.get("x").cloned().unwrap_or(json!(0));
                group["y"] = op.get("y").cloned().unwrap_or(json!(0));
                group["of"] = json!(format!("{from}.v{version}"));
                for (k, v) in op.get("fields").and_then(J::as_object).into_iter().flatten() {
                    group[k.as_str()] = v.clone();
                }
                if let Some(sc) = op.get("scale") {
                    group["scale"] = sc.clone();
                }
                let mut add = vec![(id.to_string(), group)];
                for (k, node) in entry["nodes"].as_object().into_iter().flatten() {
                    let mut n = rename_node(node, &fresh);
                    if n.get("in").is_none() {
                        n["in"] = json!(id);
                    }
                    add.push((fresh(k), n));
                }
                for (k, v) in op.get("args").and_then(J::as_object).into_iter().flatten() {
                    let target = fresh(k);
                    match add.iter_mut().find(|(i, _)| *i == target).filter(|_| params.contains(&k.as_str())) {
                        Some(slot) => slot.1["value"] = v.clone(),
                        None => return Err(Reject::new("unknown_field", format!("\"{from}\" has no parameter \"{k}\"")).hint(format!("parameters: {}", params.join(", ")))),
                    }
                }
                for (k, n) in add {
                    if !is_ident(&k) {
                        return Err(Reject::new("invalid_identifier", format!("\"{k}\" is too long or not a valid id; choose a shorter instance id")));
                    }
                    if nodes.contains_key(&k) {
                        return Err(Reject::new("exists", format!("\"{k}\" already exists in \"{space}\"")).hint("choose another id for this instance"));
                    }
                    nodes.insert(k, n);
                }
            } else {
                if w.spaces.contains_key(space) {
                    return Err(Reject::new("exists", format!("the space \"{space}\" already exists")));
                }
                w.spaces.insert(space.into(), entry["nodes"].clone());
            }
        }
        "define" => {
            let name = ident(op, "name")?;
            if expr::OPS.iter().any(|o| o.0 == name) || ["if", "map", "filter", "reduce", "var", "time", "pointer", "set", "go", "do", "run", "stop", "choose", "hover", "pressed", "focus", "window"].contains(&name) {
                return Err(Reject::new("exists", format!("\"{name}\" is a built-in name")));
            }
            let desc = text(op, "description")?;
            let params: Vec<&str> = op.get("params").and_then(J::as_array).map(|p| p.iter().filter_map(J::as_str).collect()).unwrap_or_default();
            let native = op.get("wat").and_then(J::as_str);
            if desc.is_empty() || desc.len() > 500 || params.len() > 16 || params.iter().any(|p| !is_ident(p)) || (op.get("body").is_none() && native.is_none()) {
                return Err(Reject::new("malformed_operation", "define needs name, description (1 to 500 bytes), params (up to 16 names) and either body (an expression) or wat (a WebAssembly text module)"));
            }
            let version = w.library.get(name).and_then(|c| c["version"].as_u64()).unwrap_or(0) + 1;
            let tests = op.get("tests").cloned().unwrap_or(json!([]));
            let entry = match native {
                Some(wat) => json!({"type": "function", "version": version, "description": desc, "params": params, "wat": wat, "tests": tests}),
                None => json!({"type": "function", "version": version, "description": desc, "params": params, "body": op["body"], "tests": tests}),
            };
            Arc::make_mut(&mut w.library).insert(name.into(), entry.clone());
            check_function(name, &entry, &w.library)?;
            let none = |_: &str, _: &str| Err("no entities here".to_string());
            for (i, t) in tests.as_array().into_iter().flatten().enumerate() {
                let mut call = vec![json!(name)];
                call.extend(t["args"].as_array().cloned().unwrap_or_default());
                let mut c = Compiler::new(&none, &w.library);
                let e = c.compile(&J::Array(call), 0).map_err(|m| Reject::new("test_failed", format!("test {i}: {m}")))?;
                let got = Eval::new(&[]).eval(&e).to_json();
                let close = match (got.as_f64(), t["expect"].as_f64()) {
                    (Some(a), Some(b)) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0),
                    _ => got == t["expect"],
                };
                if !close {
                    return Err(Reject::new("test_failed", format!("test {i}: {name}{} gave {got}, expected {}", t["args"], t["expect"])));
                }
            }
        }
        "register" => {
            let space = text(op, "space")?;
            let nodes = w.space(space)?.clone();
            let name = ident(op, "name")?;
            let desc = text(op, "description")?;
            if desc.is_empty() || desc.len() > 500 {
                return Err(Reject::new("malformed_operation", "description must be 1 to 500 bytes"));
            }
            let version = w.library.get(name).and_then(|c| c["version"].as_u64()).unwrap_or(0) + 1;
            let Some(root) = op.get("id").and_then(J::as_str) else {
                Arc::make_mut(&mut w.library).insert(name.into(), json!({ "version": version, "description": desc, "nodes": nodes }));
                return Ok(());
            };
            if nodes.get(root).map(|n| &n["kind"]) != Some(&json!("group")) {
                return Err(Reject::new("unknown_entity", format!("\"{root}\" is not a group in \"{space}\"")).hint("put the pieces in a group (give each `in`) and register the group"));
            }
            let inside = |id: &str| {
                let (mut at, mut steps) = (nodes.get(id).and_then(|n| n["in"].as_str()), 0);
                while let Some(g) = at {
                    if g == root {
                        return true;
                    }
                    steps += 1;
                    if steps > 64 {
                        break;
                    }
                    at = nodes.get(g).and_then(|n| n["in"].as_str());
                }
                false
            };
            let members: Vec<&String> = nodes.keys().filter(|k| inside(k)).collect();
            let prefix = format!("{root}.");
            let local = |id: &str| id.strip_prefix(&prefix).unwrap_or(id).to_string();
            let mut part = Map::new();
            for id in &members {
                let node = &nodes[*id];
                let mut used = vec![];
                node.as_object().into_iter().flatten().filter(|(k, _)| !NAMING.contains(&k.as_str()) && *k != "kind").for_each(|(_, v)| names_in(v, &mut used));
                for k in ["from", "to", "edit"] {
                    if let Some(n) = node[k].as_str() {
                        used.push(n.to_string());
                    }
                }
                names_in(&node["edit"], &mut used);
                if let Some(outside) = used.iter().find(|u| !members.iter().any(|m| m == u)) {
                    return Err(Reject::new("not_self_contained", format!("\"{id}\" refers to \"{outside}\", which is outside the group")).hint("move it into the group, or make the value a param state inside the group and bind it when placing the part"));
                }
                let mut n = rename_node(node, &local);
                if node["in"] == root {
                    n.as_object_mut().unwrap().shift_remove("in");
                }
                if part.insert(local(id), n).is_some() {
                    return Err(Reject::new("exists", format!("two entities in the group shorten to the same name \"{}\"", local(id))));
                }
            }
            let params: Vec<String> = op.get("params").and_then(J::as_array).into_iter().flatten().filter_map(J::as_str).map(|p| local(p)).collect();
            for p in &params {
                if !part.get(p).is_some_and(|n| n.get("value").is_some()) {
                    return Err(Reject::new("unknown_entity", format!("param \"{p}\" must be an entity with a value inside the group")));
                }
            }
            // the group's own fields travel with the part (its layout, its panel), except where it stood
            let mut root = nodes[root].clone();
            for k in ["x", "y", "in", "of", "kind"] {
                root.as_object_mut().unwrap().shift_remove(k);
            }
            // each parameter's declared shape is part of the capability's typed interface
            let shapes: Map<String, J> = params.iter().filter_map(|p| part.get(p).and_then(|n| n.get("shape")).map(|s| (p.clone(), s.clone()))).collect();
            Arc::make_mut(&mut w.library).insert(name.into(), json!({ "type": "part", "version": version, "description": desc, "params": params, "param_shapes": shapes, "root": rename_node(&root, &local), "nodes": part }));
        }
        "create" | "patch" | "delete" | "activate" => {
            let space = text(op, "space")?;
            let id = ident(op, "id")?;
            let nodes = w.space_mut(space)?;
            let missing = || Reject::new("unknown_entity", format!("there is no \"{id}\" in \"{space}\"")).hint(format!("list the space to see its ids"));
            match kind {
                "create" => {
                    if nodes.contains_key(id) {
                        return Err(Reject::new("exists", format!("\"{id}\" already exists in \"{space}\"")).hint("use patch to change it"));
                    }
                    let node = op.get("node").filter(|n| n.is_object()).ok_or_else(|| Reject::new("malformed_operation", "create needs a node object"))?;
                    nodes.insert(id.into(), node.clone());
                    // a worker comes with its member states, unless they are already there
                    if node["kind"] == "worker" {
                        for (m, v) in WORKER_MEMBERS {
                            let mut st = json!({"kind": "state", "value": serde_json::from_str::<J>(v).unwrap()});
                            if *m == "status" {
                                st["shape"] = J::Array(std::iter::once(json!("one")).chain(WORKER_STATUS.iter().map(|s| json!(s))).collect());
                            }
                            nodes.entry(format!("{id}.{m}")).or_insert(st);
                        }
                    }
                }
                "patch" => {
                    let fields = op.get("fields").and_then(J::as_object).ok_or_else(|| Reject::new("malformed_operation", "patch needs a fields object"))?;
                    // what a person typed into a field that shows something worked out, as for a press
                    let typed = fields.get("value").filter(|_| op["hold"] == true).and_then(|v| {
                        let nodes = w.space(space).ok()?;
                        hold(&project_quick(nodes, &w.library).ok()?, nodes, &w.library, id, v, nodes.get(id)?.get("value")?)
                    });
                    let nodes = w.space_mut(space)?;
                    let node = nodes.get_mut(id).and_then(J::as_object_mut).ok_or_else(missing)?;
                    for (k, v) in fields {
                        let v = typed.as_ref().filter(|_| k == "value").unwrap_or(v);
                        if v.is_null() {
                            node.shift_remove(k);
                        } else {
                            node.insert(k.clone(), v.clone());
                        }
                    }
                }
                "delete" => {
                    let gone = nodes.shift_remove(id).ok_or_else(missing)?;
                    if gone["kind"] == "worker" {
                        for (m, _) in WORKER_MEMBERS {
                            nodes.shift_remove(&format!("{id}.{m}"));
                        }
                    }
                    if op["tree"] == true {
                        loop {
                            let orphans: Vec<String> = nodes.iter().filter(|(_, n)| n["in"].as_str().is_some_and(|g| !nodes.contains_key(g))).map(|(k, _)| k.clone()).collect();
                            if orphans.is_empty() {
                                break;
                            }
                            orphans.iter().for_each(|k| { nodes.shift_remove(k); });
                        }
                    }
                }
                _ => {
                    let pointer = op.get("pointer").and_then(J::as_array).filter(|p| p.len() == 2).map(|p| [p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)]);
                    // a step of simulated time: the entity's tick behaviour, with ["dt"] as the seconds elapsed
                    let step = op.get("tick").and_then(J::as_f64).filter(|d| d.is_finite() && *d >= 0.0);
                    // something typed: the entity's edit behaviour, with ["typed"] as the text, or the number it reads as
                    let typed = match op.get("typed") {
                        Some(J::String(t)) => Some(t.trim().replace(',', "").parse::<f64>().ok().filter(|x| x.is_finite() && !t.trim().is_empty()).map_or(Value::str(t.as_str()), Value::Num)),
                        Some(J::Number(n)) => n.as_f64().map(Value::Num),
                        _ => None,
                    };
                    let (pointer, field) = match step {
                        Some(dt) => (Some([dt.min(1.0), 0.0]), "tick"),
                        None if typed.is_some() => (None, "edit"),
                        None => (pointer, if pointer.is_some() { "drag" } else { "action" }),
                    };
                    if let Some(done) = live::press(w, space, id, field, pointer, typed.as_ref()) {
                        return done;
                    }
                    let behaviour = {
                        let nodes = w.space(space)?;
                        let p = project_quick(nodes, &w.library).map_err(|r| prefix(r, space))?;
                        let node = p.node(id).ok_or_else(missing)?;
                        node.get(field).cloned().filter(|b| b.is_array()).ok_or_else(|| Reject::new("no_action", format!("\"{id}\" has no {field} behaviour")))?
                    };
                    // a click or typing runs step by step, like a program; a tick or drag is one simultaneous
                    // update from the state as it was, like a step of a simulation
                    let stepwise = field == "action" || field == "edit";
                    let mut linked = vec![];
                    perform(w, space, &behaviour, pointer, typed.as_ref(), stepwise, &mut linked).map_err(|r| r.at(format!("{space}/{id}.{field}")))?;
                    // once the whole action has run: what it opened and what it chose belong together
                    if !linked.is_empty() {
                        let nodes = w.space(space)?;
                        let kept: Vec<(String, J)> = match project_quick(nodes, &w.library) {
                            Ok(p) => linked.into_iter().filter_map(|(id, was)| hold(&p, nodes, &w.library, &id, &nodes.get(&id)?["value"], &was).map(|v| (id, v))).collect(),
                            Err(_) => vec![],
                        };
                        let nodes = w.space_mut(space)?;
                        for (id, v) in kept {
                            nodes[&id]["value"] = v;
                        }
                    }
                }
            }
        }
        "adopt" => {
            let given = op.get("library").and_then(J::as_object).ok_or_else(|| Reject::new("malformed_operation", "adopt needs library: an object of capabilities by name"))?;
            for (name, entry) in given {
                if !is_ident(name) || !entry.is_object() {
                    return Err(Reject::new("malformed_operation", format!("\"{name}\" is not a capability")));
                }
                // a capability the world lacks comes in; one it has is replaced only by a later version of itself
                let newer = w.library.get(name).is_none_or(|have| entry["version"].as_f64().unwrap_or(0.0) > have["version"].as_f64().unwrap_or(0.0));
                if newer {
                    Arc::make_mut(&mut w.library).insert(name.clone(), entry.clone());
                }
            }
        }
        "restore" => return Err(Reject::new("malformed_operation", "restore must be the only operation in its batch")),
        other => {
            return Err(Reject::new("unknown_operation", format!("\"{other}\" is not an operation")).hint(format!("operations: {}", OPERATIONS.iter().map(|o| o.0).collect::<Vec<_>>().join(", "))));
        }
    }
    Ok(())
}

/// Runs a behaviour against the world, step by step: each step of a `do` sees what the steps before it
/// wrote, and an `if` decides on the world as it is at that point. Simple behaviours take one projection.
/// `linked` gathers the states written whose value was worked out, each with what worked it out (see `hold`).
fn perform(w: &mut World, space: &str, b: &J, pointer: Option<[f64; 2]>, typed: Option<&Value>, stepwise: bool, linked: &mut Vec<(String, J)>) -> Res<()> {
    match b[0].as_str() {
        Some("do") if stepwise => {
            for step in b.as_array().into_iter().flatten().skip(1) {
                perform(w, space, step, pointer, typed, stepwise, linked)?;
            }
            Ok(())
        }
        Some("if") if stepwise && b.as_array().is_some_and(|a| a.len() >= 3) && needs_steps(b) => {
            let p = project_quick(w.space(space)?, &w.library).map_err(|r| prefix(r, space))?;
            let chosen = if p.truth(&b[1], &w.library, pointer, typed)? { b.get(2) } else { b.get(3) };
            match chosen {
                Some(step) => perform(w, space, step, pointer, typed, stepwise, linked),
                None => Ok(()),
            }
        }
        _ => {
            let writes: Vec<(String, J)> = {
                let nodes = w.space(space)?;
                let p = project_quick(nodes, &w.library).map_err(|r| prefix(r, space))?;
                p.run_behaviour(b, &w.library, pointer, typed)?
            };
            let nodes = w.space_mut(space)?;
            for (target, lit) in writes {
                nodes.get_mut(&target).and_then(J::as_object_mut).ok_or_else(|| Reject::new("unknown_entity", format!("\"{target}\" is a copy made by a repeated group and cannot be stored")).hint("inside a repeated group, set a state outside it: a selected index, or the data list itself with put"))?.insert("value".into(), lit).filter(formula).into_iter().for_each(|was| if !linked.iter().any(|l| l.0 == target) { linked.push((target.clone(), was)) });
            }
            Ok(())
        }
    }
}

/// Whether a stored value is worked out from others, and not plain data.
fn formula(j: &J) -> bool {
    j.as_array().is_some_and(|a| a.first().and_then(J::as_str) != Some("list") || a.iter().skip(1).any(formula))
}

/// What is stored when a person sets a state whose value is worked out, such as a menu that shows the open
/// record's status. Writing the choice over the formula would cut the link for good: the menu would go on
/// showing the first record's choice over every record opened after it, and saving would write it there. So
/// the choice holds until what the formula reads changes (another record is opened, the record is saved),
/// and the formula speaks again: `["if", ["eq", what it read then, now], the choice, the formula]`.
/// None when the state holds plain data, or its formula changes by itself (a clock, the pointer, the window).
fn hold(p: &Projection, nodes: &Map<String, J>, library: &Map<String, J>, id: &str, choice: &J, now: &J) -> Option<J> {
    const MOST: usize = 4000;
    /// Whether an expression stands on its own: it reads no name bound around it.
    fn closed(j: &J) -> bool {
        j.as_array().is_none_or(|a| a.first() != Some(&json!("var")) && a.iter().all(closed))
    }
    /// Whatever a formula reads, through the states it reads, or false when it moves by itself.
    fn inputs(j: &J, nodes: &Map<String, J>, out: &mut Vec<J>) -> bool {
        let Some(a) = j.as_array() else { return true };
        match a.first().and_then(J::as_str) {
            Some("time" | "dt" | "pointer" | "typed" | "hover" | "pressed" | "focus" | "window" | "random" | "item" | "index") => return false,
            Some("@") => {
                if let (Some(of), Some(field)) = (a.get(1).and_then(J::as_str), a.get(2).and_then(J::as_str)) {
                    if !out.contains(j) {
                        if out.len() >= 64 {
                            return false;
                        }
                        out.push(j.clone());
                        return nodes.get(of).and_then(|n| n.get(field)).is_none_or(|v| inputs(v, nodes, out));
                    }
                }
            }
            // one field of a record: which record is open is often kept in a row with other things
            Some("get") if closed(j) && !out.contains(j) && out.len() < 64 => out.push(j.clone()),
            _ => {}
        }
        a.iter().skip(1).all(|x| inputs(x, nodes, out))
    }
    let node = nodes.get(id)?;
    if node.get("shared").is_some() || node.get("source").is_some() {
        return None;
    }
    // a choice already held: the formula under it is the one to keep
    let under = now.as_array().filter(|a| a.len() == 4 && a[0] == "if" && a[1][0] == "eq" && a[1][1][0] == "list" && a[1][1][1] == a[3]).map_or(now, |a| &a[3]);
    if !formula(under) {
        return None;
    }
    let mut read = vec![];
    if !inputs(under, nodes, &mut read) {
        return None;
    }
    // what it gives is compared, and every single value behind it: two records may well have the same status
    let single = |j: &J| p.value_of(&Seen::default(), j, library, None, None).is_ok_and(|v| !matches!(v, Value::List(_) | Value::Fault(_)));
    let seen = J::Array([json!("list"), under.clone()].into_iter().chain(read.into_iter().filter(|r| r != under && single(r))).collect());
    let then = p.value_of(&Seen::default(), &seen, library, None, None).ok()?.to_literal()?;
    if then.to_string().len() + choice.to_string().len() > MOST {
        return None;
    }
    Some(json!(["if", ["eq", seen, then], choice, under]))
}

/// Whether a behaviour has a do inside it somewhere, so its steps must be taken one at a time.
fn needs_steps(b: &J) -> bool {
    b.as_array().is_some_and(|a| a.first().and_then(J::as_str) == Some("do") || a.iter().skip(1).any(needs_steps))
}

/// Applies a batch to a copy. Either every operation applies and the result is valid, or nothing changes.
/// The company's records. States that carry the same `shared` name and the same shape are one record kept in
/// several applications: a value changed in a touched space is copied to its namesakes everywhere, and a
/// state that is new takes the value the company already has. Part of applying a batch, so replaying the
/// log gives the same world.
fn share(before: &World, next: &mut World, touched: &std::collections::HashSet<String>) {
    let named = |n: &J| n["kind"] == "state" && n.get("source").is_none() && n["shared"].is_string();
    let mut changed: Vec<(String, String)> = vec![];
    let mut adopt: Vec<(String, String, J)> = vec![];
    for space in touched {
        let Some(nodes) = next.spaces.get(space).and_then(J::as_object) else { continue };
        for (id, n) in nodes.iter().filter(|(_, n)| named(n)) {
            match before.spaces.get(space).and_then(|s| s.get(id)).filter(|o| named(o) && o["shared"] == n["shared"] && o["shape"] == n["shape"]) {
                Some(old) if old.get("value") != n.get("value") => changed.push((space.clone(), id.clone())),
                Some(_) => {}
                // new here: what the company already holds under this name wins over the newcomer's value
                None => {
                    let had = before.spaces.iter().flat_map(|(_, s)| s.as_object().into_iter().flat_map(|m| m.values())).find(|o| named(o) && o["shared"] == n["shared"] && o["shape"] == n["shape"]);
                    match had.and_then(|o| o.get("value")) {
                        Some(v) => adopt.push((space.clone(), id.clone(), v.clone())),
                        None => changed.push((space.clone(), id.clone())),
                    }
                }
            }
        }
    }
    for (space, id, v) in adopt {
        next.spaces[&space][&id]["value"] = v;
    }
    for (space, id) in changed {
        let from = next.spaces[&space][&id].clone();
        let Some(value) = from.get("value").cloned() else { continue };
        let holds: Vec<String> = next.spaces.iter().filter(|(_, s)| s.as_object().is_some_and(|m| m.values().any(|n| named(n) && n["shared"] == from["shared"]))).map(|(k, _)| k.clone()).collect();
        for sp in &holds {
            let nodes = &mut next.spaces[sp.as_str()];
            for (nid, n) in nodes.as_object_mut().into_iter().flat_map(|m| m.iter_mut()) {
                if (*sp != space || *nid != id) && named(n) && n["shared"] == from["shared"] && n["shape"] == from["shape"] {
                    n["value"] = value.clone();
                }
            }
        }
    }
}

/// The fields of the record a shape describes, in order: of a row, or of the rows of a list.
fn row_fields(shape: &J) -> Option<Vec<&str>> {
    let a = shape.as_array()?;
    match a.first()?.as_str()? {
        "row" => Some(a[1..].iter().filter_map(|f| f.get(0).and_then(J::as_str)).collect()),
        "list" => row_fields(a.get(1)?),
        _ => None,
    }
}

/// Records read and changed by field name. A state's shape already says what each position of its records
/// is, so an expression may name a field instead of counting to it: ["get", record, "tasks.hours"] is the
/// hours of a record of `tasks`, ["with", record, "tasks.done", true] is that record with one field changed,
/// and ["@", "ui", "client"] is the field `client` of the single row the state `ui` holds. Each is rewritten
/// here to the position the shape gives, so the stored expression and everything after it are unchanged;
/// a name the shape does not have is refused with the names it has.
fn by_name(j: &mut J, shapes: &HashMap<String, J>) -> Res<()> {
    let J::Array(a) = j else {
        if let J::Object(m) = j {
            for (_, v) in m.iter_mut() {
                by_name(v, shapes)?;
            }
        }
        return Ok(());
    };
    for v in a.iter_mut() {
        by_name(v, shapes)?;
    }
    let index = |name: &str| -> Res<Option<usize>> {
        let Some((state, field)) = name.split_once('.') else { return Ok(None) };
        let Some(fields) = shapes.get(state).and_then(row_fields) else { return Ok(None) };
        match fields.iter().position(|f| *f == field) {
            Some(i) => Ok(Some(i)),
            None => Err(Reject::new("invalid_expression", format!("the records of \"{state}\" have no field \"{field}\" (they have: {})", fields.join(", ")))),
        }
    };
    match (a.first().and_then(J::as_str), a.len()) {
        (Some("get"), 3 | 4) => {
            if let Some(i) = a[2].as_str().map(index).transpose()?.flatten() {
                a[2] = json!(i);
            }
        }
        (Some("with"), 4) => {
            let Some(i) = a[2].as_str().map(index).transpose()?.flatten() else {
                return Err(Reject::new("invalid_expression", "with changes one field of a record: [\"with\", record, \"state.field\", value], where state is the data the record belongs to"));
            };
            *a = vec![json!("put"), a[1].take(), json!(i), a[3].take()];
        }
        (Some("@"), 3) => {
            if let (Some(state), Some(field)) = (a[1].as_str(), a[2].as_str()) {
                let row = shapes.get(state).filter(|s| s.get(0) == Some(&json!("row"))).and_then(row_fields);
                if let Some(i) = row.and_then(|f| f.iter().position(|x| *x == field)).filter(|_| !matches!(field, "value" | "kind" | "label" | "shape")) {
                    *a = vec![json!("get"), json!(["@", state, "value"]), json!(i)];
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// The operations of a batch with field names turned into positions (see `by_name`), or None when no
/// operation names one.
fn named(world: &World, ops: &[J]) -> Res<Option<Vec<J>>> {
    let text = |o: &J| serde_json::to_string(o).unwrap_or_default();
    if !ops.iter().any(|o| o["op"] != "activate" && { let t = text(o); t.contains("[\"with\",") || t.contains('.') }) {
        return Ok(None);
    }
    let mut out = ops.to_vec();
    for (n, op) in out.iter_mut().enumerate() {
        let Some(space) = op["space"].as_str().map(str::to_string) else { continue };
        if op["op"] == "activate" {
            continue;
        }
        // the shapes this operation can see: those stored, and those of states made earlier in this batch
        let mut shapes: HashMap<String, J> = world.spaces.get(&space).and_then(J::as_object).into_iter().flatten().filter(|(_, v)| v.get("shape").is_some()).map(|(k, v)| (k.clone(), v["shape"].clone())).collect();
        for earlier in &ops[..=n] {
            if earlier["space"] == space.as_str() && earlier["op"] == "create" && earlier["node"].get("shape").is_some() {
                if let Some(id) = earlier["id"].as_str() {
                    shapes.insert(id.to_string(), earlier["node"]["shape"].clone());
                }
            }
        }
        if shapes.is_empty() {
            continue;
        }
        for key in ["node", "fields", "args"] {
            if let Some(v) = op.get_mut(key) {
                by_name(v, &shapes).map_err(|mut r| {
                    r.op = Some(n);
                    r
                })?;
            }
        }
    }
    Ok(Some(out))
}

pub fn apply_batch(world: &World, ops: &[J]) -> Res<(World, Vec<FaultNote>)> {
    if ops.is_empty() || ops.len() > MAX_BATCH {
        return Err(Reject::new("limit", format!("a batch holds 1 to {MAX_BATCH} operations")));
    }
    let renamed = named(world, ops)?;
    let ops = renamed.as_deref().unwrap_or(ops);
    let mut next = world.clone();
    let mut touched = std::collections::HashSet::new();
    let mut everything = false;
    for (i, op) in ops.iter().enumerate() {
        apply_op(&mut next, op).map_err(|mut r| {
            r.op = Some(i);
            r
        })?;
        match op["space"].as_str() {
            Some(s) if op["op"] != "define" => { touched.insert(s.to_string()); }
            _ => everything = true,
        }
    }
    if !everything {
        share(world, &mut next, &touched);
    }
    // a batch of presses, ticks and typing only writes values: templates need no re-checking
    let values_only = ops.iter().all(|op| op["op"] == "activate");
    let faults = next.validate_as(if everything { None } else { Some(&touched) }, !values_only)?;
    Ok((next, faults))
}

/// Mark private fields explicitly. Recognize common generated labels from older apps.
pub fn private_field(n:&J)->bool {
    n.get("edit").is_some() && (n["secret"]==true || ["label","edit"].iter().any(|k|
        n[*k].as_str().is_some_and(|s| {
            let name=s.trim().to_ascii_lowercase();
            matches!(name.as_str(),"pass"|"secret"|"senha"|"api key"|"api_key") ||
                name.contains("password") || name.ends_with("_pass") || name.ends_with("_secret")
        })))
}
