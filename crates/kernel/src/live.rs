//! The incremental engine. A space is compiled once, its repeated groups as templates and not copy by copy, and then
//! kept: when a stored value changes, only the fields that read it are worked out again, and only what changed
//! size is laid out again.
//!
//! It answers for spaces it has understood completely. For anything else (a mistake to report, a construction it
//! does not know) it says nothing, and `project_whole` does the work from nothing. The two must always agree; the
//! tests hold one against the other.
use crate::expr::{self, Compiler, Eval, Expr, Slots, literal};
use crate::layout::{self, Kept, Kids, Measure};
use crate::{Ambient, Around, BEHAVIOUR, FIELDS, FaultNote, Frame, Index, J, KINDS, Made, Map, NAMING, Projection, Reject, Res, Row, Value, World, check_behaviour, check_value, each, find_field, holds, hot_marks, is_ident, needs_steps, run_into, shape};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Spaces kept per thread: those on screen, their miniatures, and the ones being worked in.
const KEPT: usize = 12;
/// Fields that layout reads. Others only change how a thing is drawn.
const SIZED: &[&str] = &["text", "size", "w", "h", "x", "y", "font", "spacing", "weight", "lines", "points", "pad", "gap", "cols", "align", "justify", "grow", "scroll", "scale"];
/// Fields that decide what is laid out at all.
const PLACED: &[&str] = &["show", "layout"];
/// Fields in which a fault does not take the entity out of the layout.
const SPOKEN: &[&str] = &["text", "value", "label"];
const ROOT: usize = 0;

// ---- what a space is, compiled ----

struct Ent {
    id: String,
    node: Map<String, J>,
    parent: Option<usize>,
    /// The repeated group it is in, as a scope; ROOT outside them.
    scope: usize,
    /// The scope it makes, when it is a repeated group itself.
    makes: Option<usize>,
    /// Its number as it stands outside its copies, and as one of them.
    outer: usize,
    inner: usize,
}

/// A scope holds what there is one of per item: the repeated group and what is in it. The root scope is the space.
struct Scope {
    parent: usize,
    ent: usize,
    units: Vec<usize>,
    /// Everything in the order it is declared: units, and the scopes nested here in their place.
    seq: Vec<Seq>,
    /// The scopes nested directly in this one, and their place among them.
    kids: Vec<usize>,
    nth: usize,
    /// What the rows of a new copy start as.
    rows: Vec<Row>,
    /// Names that point into a copy: unit within the scope, field, the name, and the scope that numbers it.
    names: Vec<(usize, usize, usize, usize)>,
    nodes: usize,
    faults: usize,
    /// The length of the longest name in it.
    longest: usize,
}
#[derive(Clone, Copy)]
enum Seq {
    Unit(usize),
    Scope(usize),
}

/// One entity as projected, once per copy of its scope. A repeated group gives two: the invisible state that holds
/// the list, and the group that is copied.
struct Unit {
    ent: usize,
    scope: usize,
    local: usize,
    anchor: bool,
    kind: String,
    fields: Vec<&'static str>,
    first_slot: usize,
    parent: Option<usize>,
    edits: bool,
    acts: bool,
    drags: bool,
    shape: Option<J>,
    drawn: bool,
}
pub(crate) struct Slot {
    scope: usize,
    unit: usize,
    local: usize,
    field: usize,
    node: Option<usize>,
}
/// A field that has to be worked out.
struct Node {
    slot: usize,
    scope: usize,
    /// Its place among the fields of its scope that have to be worked out.
    local: usize,
    expr: Expr,
    deps: Vec<usize>,
    items: Vec<usize>,
    time: bool,
    pointer: bool,
    window: bool,
    /// Plain data in the world: it changes when the world does, and is never evaluated.
    stored: bool,
    /// The scope whose copies this list makes.
    makes: Option<usize>,
}

pub(crate) struct Plan {
    ents: Vec<Ent>,
    by_id: HashMap<String, usize>,
    scopes: Vec<Scope>,
    units: Vec<Unit>,
    slots: Vec<Slot>,
    nodes: Vec<Node>,
    order: Vec<usize>,
    /// Spaces it leads to, by unit.
    leads: Vec<(usize, String)>,
}

impl Plan {
    /// The unit a name means when read from a scope: its fellow member, or something around the repetition.
    fn see(&self, name: &str, from: usize) -> Option<usize> {
        let ent = &self.ents[*self.by_id.get(name)?];
        if let Some(s) = ent.makes.filter(|&s| self.within(from, s)) {
            debug_assert_eq!(self.units[ent.inner].scope, s);
            return Some(ent.inner);
        }
        self.within(from, ent.scope).then_some(ent.outer)
    }
    fn within(&self, mut s: usize, of: usize) -> bool {
        loop {
            if s == of {
                return true;
            }
            if s == ROOT {
                return false;
            }
            s = self.scopes[s].parent;
        }
    }
    fn resolve(&self, name: &str, field: &str, from: usize) -> Result<usize, String> {
        let at = |id: &str| self.see(id, from).filter(|&u| id == name || self.units[u].scope == ROOT);
        // inside a copy a member is called member.3, so it has no members of its own named after it
        let inside = at(name).is_some_and(|u| self.units[u].scope != ROOT);
        let at = |id: &str| if id != name && inside { None } else { at(id) };
        let (u, k) = find_field(name, field, &at, &|u, f| self.units[u].fields.iter().position(|k| *k == f), &|u| self.units[u].fields.clone())?;
        Ok(self.units[u].first_slot + k)
    }
    /// The repeated groups around a scope, outermost first.
    fn around(&self, mut s: usize) -> Vec<(String, usize)> {
        let mut out = vec![];
        while s != ROOT {
            out.push((self.ents[self.scopes[s].ent].id.clone(), s));
            s = self.scopes[s].parent;
        }
        out.reverse();
        out
    }

    /// Understands a space, or gives None: either it has something the full projection should report, or it is
    /// built in a way only the full projection handles.
    fn new(nodes: &Map<String, J>, library: &Map<String, J>) -> Option<Plan> {
        if nodes.len() > crate::MAX_ENTITIES {
            return None;
        }
        let mut by_id = HashMap::with_capacity(nodes.len());
        let mut ents: Vec<Ent> = Vec::with_capacity(nodes.len());
        for (id, node) in nodes {
            let node = node.as_object()?;
            let kind = node.get("kind")?.as_str()?;
            if !is_ident(id) || !KINDS.iter().any(|k| k.0 == kind) {
                return None;
            }
            for (k, v) in node {
                if v.is_null() || !FIELDS.contains(&k.as_str()) || (NAMING.contains(&k.as_str()) && !(k == "edit" && v.is_array()) && !v.as_str().is_some_and(is_ident)) {
                    return None;
                }
            }
            by_id.insert(id.clone(), ents.len());
            ents.push(Ent { id: id.clone(), node: node.clone(), parent: None, scope: ROOT, makes: None, outer: 0, inner: 0 });
        }
        for e in 0..ents.len() {
            if let Some(g) = ents[e].node.get("in") {
                let g = *by_id.get(g.as_str()?)?;
                if ents[g].node["kind"] != "group" {
                    return None;
                }
                ents[e].parent = Some(g);
            }
        }
        // the repeated groups, and which one each entity is in
        let mut scopes = vec![Scope::empty(ROOT, usize::MAX)];
        for e in 0..ents.len() {
            if ents[e].node.contains_key("each") {
                if ents[e].node["kind"] != "group" {
                    return None;
                }
                ents[e].makes = Some(scopes.len());
                scopes.push(Scope::empty(ROOT, e));
            }
        }
        for e in 0..ents.len() {
            let (mut up, mut steps, mut nearest) = (ents[e].parent, 0, None);
            while let Some(g) = up {
                steps += 1;
                if g == e || steps >= 60 {
                    return None;
                }
                nearest = nearest.or(ents[g].makes);
                up = ents[g].parent;
            }
            ents[e].scope = nearest.unwrap_or(ROOT);
        }
        for s in 1..scopes.len() {
            scopes[s].parent = ents[scopes[s].ent].scope;
        }
        for s in 1..scopes.len() {
            let (mut up, mut deep) = (s, 0);
            while up != ROOT {
                up = scopes[up].parent;
                deep += 1;
            }
            if deep > 4 {
                return None;
            }
            let p = scopes[s].parent;
            scopes[s].nth = scopes[p].kids.len();
            scopes[p].kids.push(s);
        }
        // a stored name that looks like a copy's, or a theme colour inside a repetition, is for the full projection
        let repeated = |e: &Ent| e.scope != ROOT || e.makes.is_some();
        for e in &ents {
            if e.id.starts_with("theme.") && repeated(e) {
                return None;
            }
            let mut base = e.id.as_str();
            while let Some((b, _)) = base.rsplit_once('.').filter(|(_, n)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())) {
                base = b;
                if by_id.get(base).is_some_and(|&x| repeated(&ents[x])) {
                    return None;
                }
            }
        }
        // stored data is kept once, as the value it is; null marks its place here
        for e in ents.iter_mut().filter(|e| e.scope == ROOT && e.makes.is_none()) {
            if e.node["kind"] == "worker" {
                continue;
            }
            for (k, v) in e.node.iter_mut() {
                let named = matches!(k.as_str(), "color" | "fill") && v.as_str().is_some_and(|c| !c.starts_with('#'));
                let fixed = matches!(k.as_str(), "kind" | "each" | "shape" | "returns" | "shared") || NAMING.contains(&k.as_str()) || BEHAVIOUR.contains(&k.as_str());
                if !named && !fixed && literal(v, 0).is_some() {
                    *v = J::Null;
                }
            }
        }
        let mut plan = Plan { ents, by_id, scopes, units: vec![], slots: vec![], nodes: vec![], order: vec![], leads: vec![] };
        for s in 0..plan.scopes.len() {
            if s != ROOT {
                let g = plan.scopes[s].ent;
                let u = plan.unit(g, s, false);
                plan.ents[g].inner = u;
            }
            for e in 0..plan.ents.len() {
                if plan.ents[e].scope != s {
                    continue;
                }
                let made = plan.ents[e].makes;
                plan.ents[e].outer = plan.unit(e, s, made.is_some());
                if let Some(c) = made {
                    plan.scopes[s].seq.push(Seq::Scope(c));
                }
            }
        }
        for u in 0..plan.units.len() {
            if !plan.units[u].anchor {
                let p = plan.ents[plan.units[u].ent].parent;
                // a repeated group's copies sit where the group sat
                plan.units[u].parent = p.map(|p| if plan.ents[p].makes.is_some() { plan.ents[p].inner } else { plan.ents[p].outer });
            }
        }
        for u in 0..plan.units.len() {
            plan.compile(u, library)?;
            plan.check(u, library)?;
        }
        plan.sort()?;
        Some(plan)
    }

    fn unit(&mut self, e: usize, scope: usize, anchor: bool) -> usize {
        let ent = &self.ents[e];
        let u = self.units.len();
        let fields: Vec<&'static str> = if anchor {
            vec!["kind", "value"]
        } else {
            ent.node.iter().filter(|(k, v)| !(*k == "each" || *k == "shape" || *k == "returns" || BEHAVIOUR.contains(&k.as_str()) || (*k == "edit" && v.is_array()))).filter_map(|(k, _)| FIELDS.iter().find(|f| **f == k.as_str()).copied()).collect()
        };
        let kind = if anchor { "state" } else { ent.node["kind"].as_str().unwrap_or("") }.to_string();
        let has = |k: &str| !anchor && ent.node.contains_key(k);
        let drawn = !matches!(kind.as_str(), "state" | "link" | "worker");
        let unit = Unit { ent: e, scope, local: self.scopes[scope].units.len(), anchor, kind, first_slot: self.slots.len(), parent: None, edits: has("edit"), acts: has("action"), drags: has("drag"), shape: if anchor { None } else { ent.node.get("shape").cloned() }, drawn, fields };
        for k in 0..unit.fields.len() {
            self.slots.push(Slot { scope, unit: u, local: unit.local, field: k, node: None });
        }
        self.scopes[scope].units.push(u);
        self.scopes[scope].longest = self.scopes[scope].longest.max(self.ents[e].id.len());
        self.scopes[scope].seq.push(Seq::Unit(u));
        self.units.push(unit);
        u
    }

    /// Compiles the fields of a unit: those that never change are worked out here.
    fn compile(&mut self, u: usize, library: &Map<String, J>) -> Option<()> {
        let (e, scope, anchor) = (self.units[u].ent, self.units[u].scope, self.units[u].anchor);
        let repeat = self.around(scope);
        let mut row: Vec<(&'static str, Value)> = vec![];
        for (k, field) in self.units[u].fields.clone().into_iter().enumerate() {
            let slot = self.units[u].first_slot + k;
            let src = if anchor { if field == "kind" { J::from("state") } else { self.ents[e].node["each"].clone() } } else { self.ents[e].node[field].clone() };
            let mut node = Node { slot, scope, local: self.scopes[scope].nodes, expr: Expr::Time, deps: vec![], items: vec![], time: false, pointer: false, window: false, stored: false, makes: None };
            if !anchor && matches!(field, "in" | "from" | "to" | "edit") {
                let name = src.as_str()?;
                let at = self.see(name, scope)?;
                // the group of a template is the one it stood in, which has the same name unless it is a copy too
                if self.units[at].scope != ROOT {
                    self.scopes[scope].names.push((self.units[u].local, k, self.units[at].ent, self.units[at].scope));
                }
                row.push((field, Value::str(name)));
                continue;
            }
            if src.is_null() {
                node.stored = true;
            } else {
                let named = match (field, &src) {
                    ("color" | "fill", J::String(n)) if !n.starts_with('#') && library.get(n.as_str()).is_some_and(|f| f["type"] == "function" && f["params"].as_array().is_none_or(|p| p.is_empty())) => Some(json!([n])),
                    _ => None,
                };
                let res = |id: &str, f: &str| self.resolve(id, f, scope);
                let mut c = Compiler::new(&res, library);
                c.entity = 0;
                c.repeat = &repeat;
                node.expr = c.compile(named.as_ref().unwrap_or(&src), 0).ok()?;
                let (mut refs, mut items, flags) = (std::mem::take(&mut c.refs), std::mem::take(&mut c.items), (c.uses_time, c.uses_pointer, c.uses_window));
                refs.sort_unstable();
                refs.dedup();
                items.sort_unstable();
                items.dedup();
                (node.time, node.pointer, node.window) = flags;
                let indexed = reads_index(&src);
                if !(anchor && field == "value") && refs.is_empty() && items.is_empty() && !indexed && flags == (false, false, false) {
                    let v = Eval::new(&[]).eval(&node.expr);
                    if !v.is_fault() {
                        check_value(&self.ents[e].id, &self.units[u].kind, field, &v).ok()?;
                    } else {
                        self.scopes[scope].faults += 1;
                    }
                    row.push((field, v));
                    continue;
                }
                (node.deps, node.items) = (refs, items);
            }
            if anchor && field == "value" {
                node.makes = self.ents[e].makes;
            }
            self.slots[slot].node = Some(self.nodes.len());
            self.scopes[scope].nodes += 1;
            self.nodes.push(node);
            row.push((field, Value::Num(0.0)));
        }
        self.scopes[scope].rows.push(Arc::new(row));
        Some(())
    }

    /// What the full projection checks about how entities stand to each other, for one unit.
    fn check(&mut self, u: usize, library: &Map<String, J>) -> Option<()> {
        let (e, scope) = (self.units[u].ent, self.units[u].scope);
        if self.units[u].anchor {
            return Some(());
        }
        let kind = self.units[u].kind.clone();
        let node = &self.ents[e].node;
        let named = |k: &str| node.get(k).and_then(J::as_str);
        let has_value = |u: usize| self.units[u].fields.contains(&"value");
        let seen = |n: &str| self.see(n, scope);
        if kind == "link" {
            for end in ["from", "to"] {
                if self.units[seen(named(end)?)?].kind == "link" {
                    return None;
                }
            }
        }
        if kind == "worker" && (scope != ROOT
            || named("into").is_some_and(|t| !seen(t).is_some_and(has_value))
            || node.get("returns").is_some_and(|s| shape::check(s).is_err())
            || (named("mode") == Some("folder") && !node.contains_key("folder"))
            || (named("mode") == Some("build") && !node.contains_key("target")))
        {
            return None;
        }
        if let Some(a) = named("over") {
            let over = seen(a)?;
            if kind != "group" || self.units[over].scope != ROOT || self.units[over].ent == e || matches!(self.units[over].kind.as_str(), "state" | "worker" | "link") {
                return None;
            }
        }
        if (kind == "icon" && !node.contains_key("name")) || (kind == "image" && !(node.contains_key("w") && node.contains_key("h"))) || (kind == "portal" && named("space").is_none()) {
            return None;
        }
        if named("edit").is_some_and(|t| !seen(t).is_some_and(has_value)) {
            return None;
        }
        if let Some(n) = node.get("shared") {
            if !n.as_str().is_some_and(is_ident) || kind != "state" {
                return None;
            }
        }
        if let Some(s) = node.get("shape") {
            if shape::check(s).is_err() || !has_value(u) {
                return None;
            }
        }
        let repeat = self.around(scope);
        let look = |n: &str| seen(n).map(|u| (has_value(u), self.units[u].kind == "worker"));
        let res = |id: &str, f: &str| self.resolve(id, f, scope);
        let all = Around { look: &look, res: &res, library, repeat: &repeat };
        for (field, pointer_ok) in [("action", false), ("drag", true), ("tick", true)] {
            if let Some(a) = node.get(field) {
                check_behaviour(a, &all, pointer_ok, field == "action", false).ok()?;
            }
        }
        if let Some(a) = node.get("edit").filter(|a| a.is_array()) {
            check_behaviour(a, &all, false, false, true).ok()?;
        }
        let mut leads = vec![];
        if let Some(a) = node.get("action") {
            crate::destinations(a, &mut leads);
        }
        if kind == "portal" {
            leads.extend(named("space").map(str::to_string));
        }
        self.leads.extend(leads.into_iter().map(|d| (u, d)));
        Some(())
    }

    /// Puts the fields in an order where each comes after what it reads.
    fn sort(&mut self) -> Option<()> {
        let list_of = |s: usize| self.slots[self.units[self.ents[self.scopes[s].ent].outer].first_slot + 1].node;
        let mut before: Vec<Vec<usize>> = Vec::with_capacity(self.nodes.len());
        for n in &self.nodes {
            let mut d: Vec<usize> = n.deps.iter().filter_map(|&s| self.slots[s].node).collect();
            // there is nothing to work out in a copy before the list says there is one
            if n.scope != ROOT {
                d.push(list_of(n.scope)?);
            }
            d.sort_unstable();
            d.dedup();
            before.push(d);
        }
        let mut left: Vec<usize> = before.iter().map(Vec::len).collect();
        let mut after = vec![vec![]; before.len()];
        for (i, d) in before.iter().enumerate() {
            d.iter().for_each(|&j| after[j].push(i));
        }
        let mut order: Vec<usize> = (0..left.len()).filter(|&i| left[i] == 0).collect();
        let mut head = 0;
        while head < order.len() {
            let i = order[head];
            head += 1;
            // how many copies there are never depends on the pointer or the window
            if self.nodes[i].makes.is_some() && (self.nodes[i].pointer || self.nodes[i].window) {
                return None;
            }
            for &a in &after[i] {
                left[a] -= 1;
                if left[a] == 0 {
                    order.push(a);
                }
            }
        }
        if order.len() != self.nodes.len() {
            return None;
        }
        // the same for anything a list is made from
        let mut shaky: Vec<bool> = self.nodes.iter().map(|n| n.pointer || n.window).collect();
        for &i in &order {
            shaky[i] |= before[i].iter().any(|&d| shaky[d]);
            if shaky[i] && self.nodes[i].makes.is_some() {
                return None;
            }
        }
        self.order = order;
        Some(())
    }
}

/// Whether an expression reads its own position anywhere.
fn reads_index(j: &J) -> bool {
    j.as_array().is_some_and(|a| a.first().and_then(J::as_str) == Some("index") || a.iter().any(reads_index))
}

impl Scope {
    fn empty(parent: usize, ent: usize) -> Scope {
        Scope { parent, ent, units: vec![], seq: vec![], kids: vec![], nth: 0, rows: vec![], names: vec![], nodes: 0, faults: 0, longest: 0 }
    }
}

// ---- a space as it is now ----

/// The values of one copy of a scope.
struct Block {
    scope: usize,
    parent: usize,
    index: usize,
    item: Value,
    rows: Vec<Row>,
    kids: Vec<Vec<usize>>,
    /// Its units are numbered from here, for layout.
    number: usize,
    /// When each field, and the item, last changed.
    stamps: Vec<u32>,
    item_stamp: u32,
    born: u32,
    suffix: String,
}

/// Where an expression stands: in one copy, seeing it and everything around it.
pub struct Here<'a> {
    blocks: &'a [Block],
    slots: &'a [Slot],
    at: usize,
}
impl Here<'_> {
    fn up(&self, scope: usize) -> &Block {
        &self.blocks[above(self.blocks, self.at, scope)]
    }
    pub(crate) fn slot(&self, i: usize) -> Value {
        let s = &self.slots[i];
        self.up(s.scope).rows[s.local][s.field].1.clone()
    }
    pub(crate) fn item(&self, scope: usize) -> Value {
        self.up(scope).item.clone()
    }
    pub(crate) fn index(&self, scope: usize) -> usize {
        self.up(scope).index
    }
}
fn above(blocks: &[Block], mut at: usize, scope: usize) -> usize {
    while blocks[at].scope != scope {
        at = blocks[at].parent;
    }
    at
}

/// What depends only on how many copies there are.
struct Flat {
    ids: Arc<Vec<String>>,
    parent: Arc<Vec<Option<usize>>>,
    edits: Arc<Vec<bool>>,
    index: Arc<Index>,
    frame: Arc<Frame>,
    numbers: Vec<u32>,
    /// Unit and block by position, and position by number.
    places: Vec<(usize, usize)>,
    position: Vec<u32>,
}

struct Live {
    /// Sizes are remembered for one measure (see `Measure::name`).
    measure: Option<u64>,
    plan: Arc<Plan>,
    library: Map<String, J>,
    blocks: Vec<Block>,
    /// Blocks no longer used, by scope, and those in use.
    free: Vec<Vec<usize>>,
    live: Vec<Vec<usize>>,
    numbers: usize,
    entities: usize,
    now: u32,
    /// When any copy of a field, or of an item, last changed, and when a scope last got a new copy.
    node_stamps: Vec<u32>,
    item_stamps: Vec<u32>,
    born_stamps: Vec<u32>,
    time: f64,
    window: [f64; 2],
    day: i64,
    hot: Arc<Vec<u8>>,
    /// What `hot` was worked out for.
    marked: Option<[Option<String>; 3]>,
    /// Hover, pressed and focus by number, and when they last changed.
    marks: Vec<u8>,
    mark_stamps: Vec<u32>,
    faults: usize,
    /// Values that break their shape, by number.
    broken: BTreeMap<usize, String>,
    flat: Option<Arc<Flat>>,
    kids: Option<Kids>,
    kept: Kept,
    unsettled: Vec<usize>,
    all_unsettled: bool,
}

impl Live {
    fn new(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, amb: &Ambient, measure: Option<u64>) -> Option<Live> {
        let plan = Arc::new(Plan::new(nodes, library)?);
        let n = plan.scopes.len();
        let mut l = Live {
            measure,
            library: library.clone(),
            blocks: vec![],
            free: vec![vec![]; n],
            live: vec![vec![]; n],
            numbers: 0,
            entities: 0,
            now: 1,
            node_stamps: vec![0; plan.nodes.len()],
            item_stamps: vec![0; n],
            born_stamps: vec![0; n],
            time,
            window: amb.window,
            day: crate::date::today(),
            hot: Arc::new(vec![]),
            marked: None,
            marks: vec![],
            mark_stamps: vec![],
            faults: 0,
            broken: BTreeMap::new(),
            flat: None,
            kids: None,
            kept: Kept::default(),
            unsettled: vec![],
            all_unsettled: true,
            plan: plan.clone(),
        };
        let root = l.block(ROOT, 0, 0, Value::Num(0.0))?;
        debug_assert_eq!(root, 0);
        l.live[ROOT].push(0);
        for i in 0..plan.nodes.len() {
            if plan.nodes[i].stored {
                let s = &plan.slots[plan.nodes[i].slot];
                let unit = &plan.units[s.unit];
                let v = literal(&nodes[&plan.ents[unit.ent].id][unit.fields[s.field]], 0)?;
                l.assign(i, 0, v)?;
            }
        }
        l.work_out(None)?;
        l.mark(amb)?;
        Some(l)
    }

    /// A new copy of a scope, its changing fields still to be worked out.
    fn block(&mut self, scope: usize, parent: usize, index: usize, item: Value) -> Option<usize> {
        let plan = self.plan.clone();
        let sc = &plan.scopes[scope];
        self.entities += sc.units.len();
        if self.entities > crate::MAX_ENTITIES {
            return None;
        }
        let b = match self.free[scope].pop() {
            Some(b) => b,
            None => {
                let number = self.numbers;
                self.numbers += sc.units.len();
                self.kept.grow(self.numbers);
                self.marks.resize(self.numbers, 0);
                self.mark_stamps.resize(self.numbers, 0);
                self.blocks.push(Block { scope, parent, index, item: Value::Num(0.0), rows: vec![], kids: vec![], number, stamps: vec![], item_stamp: 0, born: 0, suffix: String::new() });
                self.blocks.len() - 1
            }
        };
        let suffix = if scope == ROOT { String::new() } else { format!("{}.{index}", self.blocks[parent].suffix) };
        // a name may be 64 characters long
        if suffix.len() + sc.longest > 64 {
            return None;
        }
        let mut rows = sc.rows.clone();
        let mut last: Option<(usize, usize, Value)> = None;
        for &(local, field, ent, of) in &sc.names {
            let name = match &last {
                Some((e, o, v)) if (*e, *o) == (ent, of) => v.clone(),
                _ => {
                    let at = if of == scope { suffix.as_str() } else { self.blocks[above(&self.blocks, parent, of)].suffix.as_str() };
                    Value::str(format!("{}{at}", plan.ents[ent].id))
                }
            };
            last = Some((ent, of, name.clone()));
            Arc::make_mut(&mut rows[local])[field].1 = name;
        }
        let k = &mut self.blocks[b];
        (k.scope, k.parent, k.index, k.item, k.rows, k.suffix) = (scope, parent, index, item, rows, suffix);
        k.kids = vec![vec![]; sc.kids.len()];
        k.stamps.clear();
        k.stamps.resize(sc.nodes, 0);
        (k.item_stamp, k.born) = (self.now, self.now);
        let number = k.number;
        for (i, &u) in sc.units.iter().enumerate() {
            self.kept.drop(number + i);
            self.marks[number + i] = 0;
            self.mark_stamps[number + i] = 0;
            if plan.units[u].shape.is_some() {
                self.reshape(b, u);
            }
        }
        self.faults += sc.faults;
        self.born_stamps[scope] = self.now;
        self.item_stamps[scope] = self.now;
        Some(b)
    }

    fn release(&mut self, b: usize) {
        let k = &mut self.blocks[b];
        let (scope, number, rows, kids) = (k.scope, k.number, std::mem::take(&mut k.rows), std::mem::take(&mut k.kids));
        if self.faults > 0 {
            self.faults -= rows.iter().flat_map(|r| r.iter()).filter(|(_, v)| v.is_fault()).count();
        }
        for i in 0..rows.len() {
            self.broken.remove(&(number + i));
            self.kept.drop(number + i);
        }
        self.entities -= rows.len();
        self.free[scope].push(b);
        kids.into_iter().flatten().for_each(|k| self.release(k));
    }

    /// Whether the value of a unit fits the shape it declares.
    fn reshape(&mut self, b: usize, u: usize) {
        let plan = self.plan.clone();
        let unit = &plan.units[u];
        let (Some(shape), Some(k)) = (&unit.shape, unit.fields.iter().position(|f| *f == "value")) else { return };
        let number = self.blocks[b].number + unit.local;
        match &self.blocks[b].rows[unit.local][k].1 {
            v if v.is_fault() => { self.broken.remove(&number); }
            v => match shape::fits(v, shape) {
                Ok(()) => { self.broken.remove(&number); }
                Err(m) => { self.broken.insert(number, m); }
            },
        }
    }

    /// Puts a value in a field, noting who must hear of it. None when the value may not stand there.
    fn assign(&mut self, node: usize, b: usize, v: Value) -> Option<()> {
        let plan = self.plan.clone();
        let n = &plan.nodes[node];
        let s = &plan.slots[n.slot];
        let unit = &plan.units[s.unit];
        let fresh = self.blocks[b].born == self.now;
        let old = &self.blocks[b].rows[s.local][s.field].1;
        if !(fresh && self.blocks[b].stamps[n.local] == 0) && *old == v {
            return Some(());
        }
        let field = unit.fields[s.field];
        let (was, is) = (old.is_fault(), v.is_fault());
        if !is {
            check_value(&plan.ents[unit.ent].id, &unit.kind, field, &v).ok()?;
        }
        self.faults = self.faults + usize::from(is) - usize::from(was);
        let number = self.blocks[b].number + s.local;
        Arc::make_mut(&mut self.blocks[b].rows[s.local])[s.field].1 = v;
        self.blocks[b].stamps[n.local] = self.now;
        self.node_stamps[node] = self.now;
        // a new copy has nothing to forget
        if unit.drawn && !fresh && !self.all_unsettled {
            if PLACED.contains(&field) || (was != is && !SPOKEN.contains(&field)) {
                self.all_unsettled = true;
            } else if SIZED.contains(&field) {
                self.unsettled.push(number);
            }
        }
        if unit.shape.is_some() && field == "value" {
            self.reshape(b, s.unit);
        }
        Some(())
    }

    /// Works out every field that reads something changed at `self.now`. `ambient`: what else has changed, as
    /// (time, window, pointer).
    fn work_out(&mut self, ambient: Option<(bool, bool, bool)>) -> Option<()> {
        let plan = self.plan.clone();
        let now = self.now;
        let (time, window, pointer) = ambient.unwrap_or((false, false, false));
        for &i in &plan.order {
            let n = &plan.nodes[i];
            if n.stored {
                continue;
            }
            let all = (n.time && time) || (n.window && window);
            let marked = n.pointer && pointer;
            let born = self.born_stamps[n.scope] == now;
            if all || marked || born || n.deps.iter().any(|&d| plan.slots[d].node.is_some_and(|d| self.node_stamps[d] == now)) || n.items.iter().any(|&s| self.item_stamps[s] == now) {
                let unit = plan.slots[n.slot].local;
                let blocks = std::mem::take(&mut self.live[n.scope]);
                let mut done = Some(());
                for &b in &blocks {
                    let block = &self.blocks[b];
                    let due = all || block.born == now || (marked && self.mark_stamps[block.number + unit] == now)
                        || n.deps.iter().any(|&d| {
                            let s = &plan.slots[d];
                            s.node.is_some_and(|d| self.node_stamps[d] == now && self.blocks[above(&self.blocks, b, s.scope)].stamps[plan.nodes[d].local] == now)
                        })
                        || n.items.iter().any(|&s| self.blocks[above(&self.blocks, b, s)].item_stamp == now);
                    if !due {
                        continue;
                    }
                    let v = {
                        let mut ev = Eval::over(Slots::Here(Here { blocks: &self.blocks, slots: &plan.slots, at: b }));
                        ev.time = self.time;
                        ev.window = self.window;
                        ev.hot = std::slice::from_ref(&self.marks[block.number + unit]);
                        ev.eval(&n.expr)
                    };
                    done = self.assign(i, b, v);
                    if done.is_none() {
                        break;
                    }
                }
                self.live[n.scope] = blocks;
                done?;
            }
            if let Some(c) = n.makes.filter(|_| self.node_stamps[i] == now) {
                self.repeat(i, c)?;
            }
        }
        Some(())
    }

    /// Makes the copies of a scope match the lists they are made from.
    fn repeat(&mut self, node: usize, scope: usize) -> Option<()> {
        let plan = self.plan.clone();
        let (n, s) = (&plan.nodes[node], &plan.slots[plan.nodes[node].slot]);
        let nth = plan.scopes[scope].nth;
        let holder = plan.units[plan.ents[plan.scopes[scope].ent].inner].parent;
        let mut counted = false;
        for p in self.live[n.scope].clone() {
            if self.blocks[p].stamps[n.local] != self.now {
                continue;
            }
            let Value::List(items) = self.blocks[p].rows[s.local][s.field].1.clone() else { return None };
            if items.len() > each::MAX_ITEMS {
                return None;
            }
            let mut kids = std::mem::take(&mut self.blocks[p].kids[nth]);
            for (&k, item) in kids.iter().zip(items.iter()) {
                if self.blocks[k].item != *item {
                    self.blocks[k].item = item.clone();
                    self.blocks[k].item_stamp = self.now;
                    self.item_stamps[scope] = self.now;
                }
            }
            if kids.len() != items.len() {
                counted = true;
                for k in kids.drain(items.len().min(kids.len())..) {
                    self.release(k);
                }
                for i in kids.len()..items.len() {
                    kids.push(self.block(scope, p, i, items[i].clone())?);
                }
                if let Some(h) = holder {
                    let u = &plan.units[h];
                    let b = above(&self.blocks, p, u.scope);
                    self.unsettled.push(self.blocks[b].number + u.local);
                }
            }
            self.blocks[p].kids[nth] = kids;
        }
        if counted {
            (self.flat, self.kids, self.marked) = (None, None, None);
            self.gather(scope);
        }
        Some(())
    }
    /// The blocks in use of a scope and of those inside it.
    fn gather(&mut self, scope: usize) {
        let plan = self.plan.clone();
        let sc = &plan.scopes[scope];
        let mut list = std::mem::take(&mut self.live[scope]);
        list.clear();
        for &p in &self.live[sc.parent] {
            list.extend_from_slice(&self.blocks[p].kids[sc.nth]);
        }
        self.live[scope] = list;
        sc.kids.iter().for_each(|&c| self.gather(c));
    }

    /// Brings hover, pressed and focus up to date.
    fn mark(&mut self, amb: &Ambient) -> Option<()> {
        let now = [amb.hover.clone(), amb.pressed.clone(), amb.focus.clone()];
        if self.marked.as_ref() == Some(&now) {
            return Some(());
        }
        self.marked = Some(now);
        let plan = self.plan.clone();
        let reads = plan.nodes.iter().any(|n| n.pointer && !self.live[n.scope].is_empty());
        let hot = if reads && (amb.hover.is_some() || amb.pressed.is_some() || amb.focus.is_some()) {
            let f = self.flat()?;
            let unit = |e: usize| &plan.units[f.places[e].0];
            hot_marks(&f.parent, &f.index, amb, &|e| unit(e).edits, &|e| unit(e).acts || unit(e).edits || unit(e).drags)
        } else {
            vec![]
        };
        if hot.is_empty() && self.hot.is_empty() {
            return Some(());
        }
        let f = self.flat()?;
        self.now += 1;
        let mut any = false;
        for (e, &u) in f.numbers.iter().enumerate() {
            let m = hot.get(e).copied().unwrap_or(0);
            if self.marks[u as usize] != m {
                self.marks[u as usize] = m;
                self.mark_stamps[u as usize] = self.now;
                any = true;
            }
        }
        self.hot = Arc::new(hot);
        if any {
            self.work_out(Some((false, false, true)))?;
        }
        Some(())
    }

    /// Takes in the world as it is now. False when it is not the space this was made from, or differs from it in
    /// more than stored values. None when it no longer works out.
    fn take_in(&mut self, nodes: &Map<String, J>, library: &Map<String, J>, time: f64, amb: &Ambient) -> Option<bool> {
        let plan = self.plan.clone();
        if nodes.len() != plan.ents.len() || self.day != crate::date::today() {
            return Some(false);
        }
        let mut changed: Vec<(usize, Value)> = vec![];
        for ((id, node), ent) in nodes.iter().zip(&plan.ents) {
            let Some(node) = node.as_object().filter(|n| *id == ent.id && n.len() == ent.node.len()) else { return Some(false) };
            for ((k, v), (mine, had)) in node.iter().zip(&ent.node) {
                if k != mine {
                    return Some(false);
                }
                if had.is_null() {
                    let s = plan.units[ent.outer].first_slot + plan.units[ent.outer].fields.iter().position(|f| *f == k.as_str())?;
                    let slot = &plan.slots[s];
                    let old = &self.blocks[0].rows[slot.local][slot.field].1;
                    match absorb(v, old, 0) {
                        Some(None) => {}
                        Some(Some(new)) => changed.push((slot.node?, new)),
                        None => return Some(false),
                    }
                } else if v != had {
                    return Some(false);
                }
            }
        }
        if *library != self.library {
            return Some(false);
        }
        let ambient = (self.time != time, self.window != amb.window, false);
        if !changed.is_empty() || ambient.0 || ambient.1 {
            self.now += 1;
            (self.time, self.window) = (time, amb.window);
            for (n, v) in changed {
                self.assign(n, 0, v)?;
            }
            self.work_out(Some(ambient))?;
        }
        self.mark(amb)?;
        Some(true)
    }

    fn flat(&mut self) -> Option<Arc<Flat>> {
        if let Some(f) = &self.flat {
            return Some(f.clone());
        }
        let plan = self.plan.clone();
        let mut places: Vec<(usize, usize)> = Vec::with_capacity(self.entities);
        fn walk(l: &Live, b: usize, out: &mut Vec<(usize, usize)>) {
            for s in &l.plan.scopes[l.blocks[b].scope].seq {
                match *s {
                    Seq::Unit(u) => out.push((u, b)),
                    Seq::Scope(c) => l.blocks[b].kids[l.plan.scopes[c].nth].iter().for_each(|&k| walk(l, k, out)),
                }
            }
        }
        walk(self, 0, &mut places);
        let n = places.len();
        let mut position = vec![u32::MAX; self.numbers];
        let mut numbers = Vec::with_capacity(n);
        for (e, &(u, b)) in places.iter().enumerate() {
            let number = self.blocks[b].number + plan.units[u].local;
            position[number] = e as u32;
            numbers.push(number as u32);
        }
        let mut ids = Vec::with_capacity(n);
        let mut index = Index::with_capacity_and_hasher(n, Default::default());
        let mut parent = Vec::with_capacity(n);
        for (e, &(u, b)) in places.iter().enumerate() {
            let unit = &plan.units[u];
            let (id, suffix) = (&plan.ents[unit.ent].id, &self.blocks[b].suffix);
            let mut full = String::with_capacity(id.len() + suffix.len());
            full.push_str(id);
            full.push_str(suffix);
            index.insert(full.clone(), e);
            ids.push(full);
            parent.push(unit.parent.map(|p| position[self.blocks[above(&self.blocks, b, plan.units[p].scope)].number + plan.units[p].local] as usize));
        }
        let rows: Vec<Row> = places.iter().map(|&(u, b)| self.blocks[b].rows[plan.units[u].local].clone()).collect();
        let copies = Copies { plan: plan.clone(), places: places.iter().map(|&(u, b)| (u as u32, b as u32)).collect(), blocks: self.blocks.iter().map(|b| (b.scope as u32, b.index as u32, b.parent as u32)).collect() };
        let frame = Frame::new(&parent, &rows, places.iter().map(|&(u, _)| plan.units[u].acts).collect(), Made::Copies(copies));
        let f = Arc::new(Flat { ids: Arc::new(ids), parent: Arc::new(parent), edits: Arc::new(places.iter().map(|&(u, _)| plan.units[u].edits).collect()), index: Arc::new(index), frame: Arc::new(frame), numbers, places, position });
        self.flat = Some(f.clone());
        Some(f)
    }

    /// The fields that hold faults, and the values that break their shape, as the full projection lists them.
    fn notes(&mut self) -> Option<Vec<FaultNote>> {
        if self.faults == 0 && self.broken.is_empty() {
            return Some(vec![]);
        }
        let f = self.flat()?;
        let mut out = vec![];
        if self.faults > 0 {
            for (e, &(u, b)) in f.places.iter().enumerate() {
                for (k, v) in self.blocks[b].rows[self.plan.units[u].local].iter() {
                    if let Value::Fault(m) = v {
                        out.push(FaultNote { at: format!("{}.{k}", f.ids[e]), message: m.to_string() });
                    }
                }
            }
        }
        let mut broken: Vec<(u32, &String)> = self.broken.iter().map(|(&n, m)| (f.position[n], m)).collect();
        broken.sort_unstable();
        out.extend(broken.into_iter().map(|(e, m)| FaultNote { at: format!("{}.value", f.ids[e as usize]), message: format!("{}{m}", crate::CONTRACT) }));
        Some(out)
    }

    fn projection(&mut self, measure: &dyn Measure) -> Option<Projection> {
        let plan = self.plan.clone();
        let f = self.flat()?;
        let n = f.places.len();
        let rows = f.places.iter().map(|&(u, b)| self.blocks[b].rows[plan.units[u].local].clone()).collect();
        let reads = |what: fn(&Node) -> bool| plan.nodes.iter().any(|n| what(n) && !self.live[n.scope].is_empty());
        let (uses_time, uses_pointer, uses_window) = (reads(|n| n.time), reads(|n| n.pointer), reads(|n| n.window));
        let mut p = Projection {
            ids: f.ids.clone(), rows, faults: self.notes()?, parent: f.parent.clone(), layout: vec![], wrap: vec![], edits: f.edits.clone(), fit: vec![], most: vec![],
            uses_time, uses_pointer, uses_window, window: self.window, hot: self.hot.clone(), index: f.index.clone(), offsets: HashMap::new(), frame: f.frame.clone(),
        };
        if self.all_unsettled || measure.name().is_none() {
            self.kept = Kept::new(self.numbers);
            self.kids = None;
        } else {
            // whatever holds a thing that changed size has to look again, up to the space itself
            for &u in &self.unsettled {
                let mut at = Some(f.position[u]).filter(|&e| e != u32::MAX).map(|e| e as usize);
                while let Some(e) = at {
                    self.kept.unsettle(f.numbers[e] as usize);
                    at = f.parent[e];
                }
            }
        }
        self.unsettled.clear();
        self.all_unsettled = false;
        let kids = self.kids.get_or_insert_with(|| Kids::new(&p));
        layout::rearrange(&p, measure, kids, &f.numbers, &mut self.kept);
        let k = &self.kept;
        p.layout = Vec::with_capacity(n);
        p.layout.extend(f.numbers.iter().map(|&u| k.out[u as usize]));
        p.wrap = f.numbers.iter().map(|&u| k.wrap[u as usize]).collect();
        p.fit = f.numbers.iter().map(|&u| k.fit[u as usize]).collect();
        p.most = f.numbers.iter().map(|&u| k.most[u as usize]).collect();
        crate::settle(&mut p);
        Some(p)
    }

    /// The unit and block a name means in the space as projected: "row", or "row.3" for a copy.
    fn find(&self, id: &str) -> Option<(usize, usize)> {
        let (mut base, mut at) = (id, vec![]);
        loop {
            if let Some(&e) = self.plan.by_id.get(base) {
                let ent = &self.plan.ents[e];
                let (u, scope) = match ent.makes {
                    Some(s) if self.depth(s) == at.len() => (ent.inner, s),
                    _ if self.depth(ent.scope) == at.len() => (ent.outer, ent.scope),
                    _ => return None,
                };
                let mut path = vec![];
                let mut s = scope;
                while s != ROOT {
                    path.push(s);
                    s = self.plan.scopes[s].parent;
                }
                let mut b = 0;
                for (s, i) in path.into_iter().rev().zip(at.into_iter().rev()) {
                    b = *self.blocks[b].kids[self.plan.scopes[s].nth].get(i)?;
                }
                return Some((u, b));
            }
            let (b, n) = base.rsplit_once('.')?;
            // a copy is named by its plain number: "row.03" is nobody
            at.push(n.parse::<usize>().ok().filter(|i| i.to_string() == n)?);
            base = b;
        }
    }
    fn depth(&self, mut s: usize) -> usize {
        let mut d = 0;
        while s != ROOT {
            d += 1;
            s = self.plan.scopes[s].parent;
        }
        d
    }

    /// What an expression of a behaviour comes to now.
    fn value_of(&self, j: &J, pointer: Option<[f64; 2]>, typed: Option<&Value>) -> Res<Value> {
        let seen = std::cell::RefCell::new(vec![]);
        let res = |id: &str, field: &str| {
            // one position per unit and block, so a place can be given as a number
            let found = std::cell::RefCell::new(vec![]);
            let at = |id: &str| self.find(id).map(|f| { found.borrow_mut().push(f); found.borrow().len() - 1 });
            let unit = |i: usize| &self.plan.units[found.borrow()[i].0];
            let (i, k) = find_field(id, field, &at, &|i, f| unit(i).fields.iter().position(|k| *k == f), &|i| unit(i).fields.clone())?;
            let (u, b) = found.borrow()[i];
            seen.borrow_mut().push(self.blocks[b].rows[self.plan.units[u].local][k].1.clone());
            Ok(seen.borrow().len() - 1)
        };
        let mut c = Compiler::new(&res, &self.library);
        c.pointer_ok = pointer.is_some();
        c.typed_ok = typed.is_some();
        let e = c.compile(j, 0).map_err(|m| Reject::new("invalid_expression", m))?;
        let slots = seen.borrow();
        let mut ev = Eval::new(&slots);
        ev.pointer = pointer.unwrap_or([0.0; 2]);
        ev.typed = typed.cloned();
        ev.window = self.window;
        Ok(ev.eval(&e))
    }

    /// Runs the behaviour of an entity: what it leaves in the states it sets.
    fn press(&mut self, id: &str, field: &str, pointer: Option<[f64; 2]>, typed: Option<&Value>) -> Option<Vec<(String, J)>> {
        let (u, b) = self.find(id).filter(|f| !self.plan.units[f.0].anchor)?;
        let copies = Copies { plan: self.plan.clone(), places: vec![(u as u32, b as u32)], blocks: self.blocks.iter().map(|b| (b.scope as u32, b.index as u32, b.parent as u32)).collect() };
        let behaviour = copies.field(0, field).filter(J::is_array)?;
        let mut wrote = vec![];
        self.perform(&behaviour, pointer, typed, field == "action" || field == "edit", &mut wrote)?;
        wrote.into_iter().map(|n| {
            let s = &self.plan.slots[self.plan.nodes[n].slot];
            Some((self.plan.ents[self.plan.units[s.unit].ent].id.clone(), self.blocks[0].rows[s.local][s.field].1.to_literal()?))
        }).collect()
    }

    /// Runs a behaviour as `perform` does, keeping what it writes. None when the full way has to be taken.
    fn perform(&mut self, b: &J, pointer: Option<[f64; 2]>, typed: Option<&Value>, stepwise: bool, wrote: &mut Vec<usize>) -> Option<()> {
        match b[0].as_str() {
            Some("do") if stepwise => b.as_array()?.iter().skip(1).try_for_each(|s| self.perform(s, pointer, typed, stepwise, wrote)),
            Some("if") if stepwise && b.as_array().is_some_and(|a| a.len() >= 3) && needs_steps(b) => {
                let yes = holds(self.value_of(&b[1], pointer, typed).ok()?).ok()?;
                match if yes { b.get(2) } else { b.get(3) } {
                    Some(s) => self.perform(s, pointer, typed, stepwise, wrote),
                    None => Some(()),
                }
            }
            _ => {
                let mut writes = vec![];
                run_into(b, &|e| self.value_of(e, pointer, typed), &mut writes).ok()?;
                let plan = self.plan.clone();
                self.now += 1;
                for (target, v) in writes {
                    let ent = &plan.ents[*plan.by_id.get(&target)?];
                    if ent.scope != ROOT || ent.makes.is_some() {
                        return None;
                    }
                    let k = plan.units[ent.outer].fields.iter().position(|f| *f == "value")?;
                    let node = plan.slots[plan.units[ent.outer].first_slot + k].node.filter(|&n| plan.nodes[n].stored)?;
                    self.assign(node, 0, storable(&v, 0)?)?;
                    if !wrote.contains(&node) {
                        wrote.push(node);
                    }
                }
                self.work_out(None)
            }
        }
    }
}

/// The value as it will read once written into the world, or None when it may not be written: too long, too deep.
fn storable(v: &Value, depth: usize) -> Option<Value> {
    if depth > expr::MAX_DEPTH {
        return None;
    }
    match v {
        // minus zero is written as 0
        Value::Num(x) if *x == 0.0 => Some(Value::Num(0.0)),
        Value::Num(x) => x.is_finite().then_some(Value::Num(*x)),
        Value::Str(s) => (s.len() <= expr::MAX_TEXT).then(|| v.clone()),
        Value::Bool(_) => Some(v.clone()),
        Value::Fault(_) => None,
        Value::List(l) => {
            if l.len() > expr::MAX_LIST {
                return None;
            }
            let plain = |v: &Value| match v {
                Value::Num(x) => x.is_finite() && (*x != 0.0 || x.is_sign_positive()),
                Value::Str(s) => s.len() <= expr::MAX_TEXT,
                Value::Bool(_) => true,
                _ => false,
            };
            fn fine(v: &Value, depth: usize, plain: &dyn Fn(&Value) -> bool) -> bool {
                match v {
                    Value::List(l) => depth <= expr::MAX_DEPTH && l.len() <= expr::MAX_LIST && l.iter().all(|x| fine(x, depth + 1, plain)),
                    v => plain(v),
                }
            }
            if l.iter().all(|x| fine(x, depth + 1, &plain)) {
                return Some(v.clone());
            }
            Some(Value::list(l.iter().map(|x| storable(x, depth + 1)).collect::<Option<_>>()?))
        }
    }
}

/// Reads stored data against the value it had: Some(None) when it is the same, Some(Some(new)) when it changed,
/// sharing every part that did not, and None when it is not plain data any more.
fn absorb(j: &J, old: &Value, depth: usize) -> Option<Option<Value>> {
    if same(j, old) {
        return Some(None);
    }
    match (j, old) {
        (J::Array(a), Value::List(l)) if depth < expr::MAX_DEPTH && a.len() <= expr::MAX_LIST + 1 && a.first().and_then(J::as_str) == Some("list") => {
            let mut out = Vec::with_capacity(a.len() - 1);
            for (i, x) in a[1..].iter().enumerate() {
                out.push(match l.get(i) {
                    Some(o) => absorb(x, o, depth + 1)?.unwrap_or_else(|| o.clone()),
                    None => literal(x, depth + 1)?,
                });
            }
            Some(Some(Value::list(out)))
        }
        _ => literal(j, depth).map(Some),
    }
}
fn same(j: &J, v: &Value) -> bool {
    match (j, v) {
        (J::Number(n), Value::Num(x)) => n.as_f64() == Some(*x),
        (J::String(a), Value::Str(b)) => a.as_str() == &**b,
        (J::Bool(a), Value::Bool(b)) => a == b,
        (J::Array(a), Value::List(l)) => a.len() == l.len() + 1 && a[0].as_str() == Some("list") && a[1..].iter().zip(l.iter()).all(|(j, v)| same(j, v)),
        _ => false,
    }
}

// ---- entities as they would be stored ----

/// Writes out a copy's fields from its template, for those who ask.
pub(crate) struct Copies {
    plan: Arc<Plan>,
    places: Vec<(u32, u32)>,
    /// Scope, index and parent of each block.
    blocks: Vec<(u32, u32, u32)>,
}
impl Copies {
    pub(crate) fn node(&self, e: usize, rows: &[Row]) -> Option<J> {
        let (u, _) = self.places[e];
        let unit = &self.plan.units[u as usize];
        let mut m = self.filled(e, None);
        if unit.anchor {
            return Some(json!({"kind": "state", "value": m.shift_remove("each")?}));
        }
        for (k, v) in m.iter_mut().filter(|(_, v)| v.is_null()) {
            *v = rows[e].iter().find(|(f, _)| *f == k.as_str())?.1.to_literal()?;
        }
        Some(J::Object(m))
    }
    /// A field that is not data: an action, a drag, an edit.
    pub(crate) fn field(&self, e: usize, name: &str) -> Option<J> {
        self.filled(e, Some(name)).shift_remove(name)
    }
    /// The stored fields (or one of them) with every item, index and fellow member around it filled in.
    fn filled(&self, e: usize, only: Option<&str>) -> Map<String, J> {
        let plan = &*self.plan;
        let (u, b) = self.places[e];
        let unit = &plan.units[u as usize];
        let ent = &plan.ents[unit.ent];
        let mut fields: Map<String, J> = ent.node.iter().filter(|(k, _)| only.is_none_or(|o| o == k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut path = vec![];
        let mut at = self.blocks[b as usize];
        while at.0 as usize != ROOT {
            path.push((at.0 as usize, at.1 as usize));
            at = self.blocks[at.2 as usize];
        }
        let mut suffix = String::new();
        for (s, i) in path.into_iter().rev() {
            let g = plan.scopes[s].ent;
            let mine: Vec<String> = plan.ents.iter().enumerate().filter(|(x, m)| *x == g || plan.within(m.scope, s)).map(|(_, m)| format!("{}{suffix}", m.id)).collect();
            let mine: HashSet<&str> = mine.iter().map(String::as_str).collect();
            let is_self = unit.ent == g;
            let is_template = ent.makes.is_some() && !is_self;
            fields = each::member(fields.iter(), is_self, is_template, is_self || ent.scope == s, &format!("{}{suffix}", plan.ents[g].id), i, &mine);
            suffix = format!("{suffix}.{i}");
        }
        fields
    }
    pub(crate) fn leads_to(&self, mut say: impl FnMut(usize, Option<&J>, Option<&str>)) {
        for (e, (u, _)) in self.places.iter().enumerate() {
            for (_, d) in self.plan.leads.iter().filter(|l| l.0 == *u as usize) {
                say(e, None, Some(d));
            }
        }
    }
}

// ---- the ones being kept ----

thread_local! {
    static LIVE: std::cell::RefCell<Vec<Live>> = const { std::cell::RefCell::new(vec![]) };
    static ANSWERS: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
    static REST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Has this thread work everything out from nothing, for holding one way against the other.
#[doc(hidden)]
pub fn rest(on: bool) {
    REST.with(|r| r.set(on));
}
/// How many projections this thread has answered here, and how many it left to the full way.
#[doc(hidden)]
pub fn answers() -> (u64, u64) {
    ANSWERS.with(std::cell::Cell::get)
}

/// Runs `work` with the live form of a space, brought up to date with it. None when there is none. `work` also says
/// whether the live form is still good afterwards.
fn with<T>(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, amb: &Ambient, measure: Option<u64>, work: impl FnOnce(&mut Live) -> (Option<T>, bool)) -> Option<T> {
    if REST.with(std::cell::Cell::get) {
        return None;
    }
    // taken out while in use, so nothing is kept of one that fails half way
    let mut all = LIVE.with(|l| std::mem::take(&mut *l.borrow_mut()));
    let mut found = None;
    for i in 0..all.len() {
        if all[i].measure != measure {
            continue;
        }
        match all[i].take_in(nodes, library, time, amb) {
            Some(false) => {}
            Some(true) => {
                found = Some(all.remove(i));
                break;
            }
            None => {
                all.remove(i);
                break;
            }
        }
    }
    let mut out = None;
    if let Some(mut l) = found.or_else(|| Live::new(nodes, library, time, amb, measure)) {
        let good;
        (out, good) = work(&mut l);
        if good {
            all.insert(0, l);
            all.truncate(KEPT);
        }
    }
    LIVE.with(|l| *l.borrow_mut() = all);
    out
}

/// A space worked out, if this engine can.
pub(crate) fn project(nodes: &Map<String, J>, library: &Map<String, J>, time: f64, measure: &dyn Measure, amb: &Ambient, check: bool) -> Option<Projection> {
    if REST.with(std::cell::Cell::get) {
        return None;
    }
    let p = with(nodes, library, time, amb, measure.name(), |l| {
        // a template without items is checked as if it had one, which only the full projection does
        if check && l.plan.scopes.iter().enumerate().skip(1).any(|(s, sc)| l.live[s].is_empty() || l.live[sc.parent].iter().any(|&p| l.blocks[p].kids[sc.nth].is_empty())) {
            return (None, true);
        }
        let p = l.projection(measure);
        let good = p.is_some();
        (p, good)
    });
    ANSWERS.with(|a| a.set(match (a.get(), &p) { ((y, n), Some(_)) => (y + 1, n), ((y, n), None) => (y, n + 1) }));
    p
}

/// The faults of a space after a change of values, if this engine can tell. `exists`: whether a space exists.
pub(crate) fn faults(nodes: &Map<String, J>, library: &Map<String, J>, exists: &dyn Fn(&str) -> bool) -> Option<Vec<FaultNote>> {
    with(nodes, library, 0.0, &Ambient::default(), Some(0), |l| if l.plan.leads.iter().all(|(_, d)| exists(d)) { (l.notes(), true) } else { (None, true) })
}

/// Runs the behaviour of an entity and writes what it sets into the world, if this engine can.
pub(crate) fn press(w: &mut World, space: &str, id: &str, field: &str, pointer: Option<[f64; 2]>, typed: Option<&Value>) -> Option<Res<()>> {
    let nodes = w.spaces.get(space)?.as_object()?;
    let writes = with(nodes, &w.library, 0.0, &Ambient::default(), Some(0), |l| {
        let writes = l.press(id, field, pointer, typed);
        let good = writes.is_some();
        (writes, good)
    })?;
    let nodes = w.spaces.get_mut(space)?.as_object_mut()?;
    for (target, v) in writes {
        nodes.get_mut(&target)?.as_object_mut()?.insert("value".into(), v);
    }
    Some(Ok(()))
}
