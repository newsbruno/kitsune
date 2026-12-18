//! Layout: a group with `layout` places its members, sizes itself to them, and can be placed
//! by its own parent in turn. Positions come out of this pass; expressions never read them,
//! so there is nothing to cycle on.
//!
//!   layout   "row" | "column" | "grid"
//!   gap      space between members                pad      space inside the edge
//!   align    cross axis: start | center | end | stretch (default stretch)
//!   justify  main axis:  start | center | end | between
//!   cols     columns of a grid                    w, h     fixed size; otherwise the content's
//!   grow     on a member: its share of leftover space along the main axis
//!   show     false: the entity and all it holds take no room and are not drawn (screens, tabs, dialogs)
//!   scroll   true on a group with a fixed h: its content may be taller and scrolls inside it
use crate::{Projection, Value};

/// How large a piece of text is. The kernel has no fonts; whoever draws supplies the real answer.
pub trait Measure {
    /// (width, height) of `text` at `size`, broken at `wrap` when given. A word wider than `wrap` is broken
    /// across lines; without `breaking` (text that is only read), one in a box too narrow for eight of its
    /// letters is kept on one line ending in an ellipsis.
    fn text(&self, text: &str, size: f64, font: Font, weight: f64, wrap: Option<f64>, breaking: bool) -> (f64, f64);
    /// A number that is the same only for measures that always agree, so sizes may be remembered from one
    /// projection to the next. None: never remembered.
    fn name(&self) -> Option<u64> {
        None
    }
}

/// The face a text is set in: sans unless mono or serif, with `spacing` extra pixels between letters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Font {
    pub mono: bool,
    pub serif: bool,
    pub spacing: f64,
}
impl Font {
    pub fn of(p: &Projection, e: usize) -> Font {
        let name = p.text(e, "font");
        Font { mono: name.as_deref() == Some("mono"), serif: name.as_deref() == Some("serif"), spacing: p.num(e, "spacing", 0.0).clamp(-4.0, 40.0) }
    }
    /// The font-free estimate of one character's width at a size.
    pub fn per(&self, size: f64) -> f64 {
        size * if self.mono { 0.6 } else if self.serif { 0.52 } else { 0.54 } + self.spacing
    }
}

/// A font-free estimate, used where nothing is drawn: validation, tests, queries.
pub struct Estimate;
impl Measure for Estimate {
    fn name(&self) -> Option<u64> {
        Some(0)
    }
    fn text(&self, text: &str, size: f64, font: Font, _weight: f64, wrap: Option<f64>, breaking: bool) -> (f64, f64) {
        let per = font.per(size);
        let (mut widest, mut lines) = (0.0f64, 0usize);
        for para in text.split('\n') {
            let mut used = 0.0;
            lines += 1;
            for word in para.split(' ') {
                let mut w = word.chars().count() as f64 * per;
                if let Some(limit) = wrap {
                    if used > 0.0 && used + per + w > limit {
                        widest = widest.max(used);
                        used = 0.0;
                        lines += 1;
                    }
                    // a word wider than the line is broken across lines, as the renderer does
                    let fit = (limit / per).floor().max(1.0);
                    if w > limit && !breaking && fit < 8.0 {
                        w = limit;
                    } else if w > limit && word.chars().count() as f64 > fit {
                        let full = (word.chars().count() as f64 / fit).ceil();
                        lines += full as usize - 1;
                        widest = widest.max(fit * per);
                        w -= (full - 1.0) * fit * per;
                    }
                }
                used += w + if used > 0.0 { per } else { 0.0 };
            }
            widest = widest.max(used);
        }
        (widest, lines.max(1) as f64 * size * 1.25)
    }
}

/// The members each group lays out, in order.
#[derive(Default)]
pub(crate) struct Kids {
    starts: Vec<u32>,
    list: Vec<usize>,
}
impl Kids {
    fn of(&self, e: usize) -> &[usize] {
        &self.list[self.starts[e] as usize..self.starts[e + 1] as usize]
    }
    pub(crate) fn new(p: &Projection) -> Kids {
        // hidden: itself or anything around it
        let mut hidden: Vec<Option<bool>> = vec![None; p.ids.len()];
        let mut chain = vec![];
        for e in 0..p.ids.len() {
            let mut at = Some(e);
            while let Some(i) = at.filter(|&i| hidden[i].is_none()) {
                chain.push(i);
                at = p.parent[i];
            }
            let mut above = at.is_some_and(|i| hidden[i] == Some(true));
            while let Some(i) = chain.pop() {
                above |= p.field(i, "show").is_some_and(|v| !v.truthy());
                hidden[i] = Some(above);
            }
        }
        let mut kids = Kids { starts: Vec::with_capacity(p.ids.len() + 1), list: Vec::with_capacity(p.ids.len()) };
        for g in 0..p.ids.len() {
            kids.starts.push(kids.list.len() as u32);
            // a popover is placed beside its anchor afterwards, not among its parent's members
            kids.list.extend(p.members(g).filter(|&e| {
                !matches!(p.kind(e), "state" | "link" | "worker") && !p.floats(e) && hidden[e] != Some(true) && !p.rows[e].iter().any(|(k, v)| v.is_fault() && *k != "text" && *k != "value" && *k != "label")
            }));
        }
        kids.starts.push(kids.list.len() as u32);
        kids
    }
}

/// What layout found out about one entity, good until something in it changes.
#[derive(Clone, Copy)]
struct Known {
    /// Sizes by the width on offer (its bits; NO_OFFER for none).
    sizes: [(u64, f64, f64); 6],
    count: u8,
    figure: f64,
    narrowest: [f64; 2],
    placed: (f64, f64),
}
const NO_OFFER: u64 = u64::MAX;
impl Known {
    const NOTHING: Known = Known { sizes: [(0, 0.0, 0.0); 6], count: 0, figure: f64::NAN, narrowest: [f64::NAN; 2], placed: (f64::NAN, f64::NAN) };
}

/// Where everything was put, and what is known about it, kept between projections. Entities are numbered by the
/// caller in a way that stays the same while others come and go.
#[derive(Default)]
pub(crate) struct Kept {
    known: std::cell::RefCell<Vec<Known>>,
    pub(crate) out: Vec<Option<[f64; 4]>>,
    pub(crate) wrap: Vec<Option<f64>>,
    pub(crate) fit: Vec<f64>,
    pub(crate) most: Vec<usize>,
}
impl Kept {
    pub(crate) fn new(n: usize) -> Kept {
        let mut k = Kept::default();
        k.grow(n);
        k
    }
    pub(crate) fn grow(&mut self, n: usize) {
        self.known.get_mut().resize(n, Known::NOTHING);
        self.out.resize(n, None);
        self.wrap.resize(n, None);
        self.fit.resize(n, 1.0);
        self.most.resize(n, 0);
    }
    /// Forgets an entity altogether: it is gone, or another takes its number.
    pub(crate) fn drop(&mut self, u: usize) {
        self.known.get_mut()[u] = Known::NOTHING;
        self.out[u] = None;
        self.wrap[u] = None;
        self.fit[u] = 1.0;
        self.most[u] = 0;
    }
    /// Forgets what is known about an entity's size. Returns false if nothing was.
    pub(crate) fn unsettle(&mut self, u: usize) {
        self.known.get_mut()[u] = Known::NOTHING;
    }
}

struct Pass<'a> {
    p: &'a Projection,
    m: &'a dyn Measure,
    kids: &'a Kids,
    /// The number each entity has in `kept`; None when they are the same and nothing is remembered.
    numbers: Option<&'a [u32]>,
    kept: &'a mut Kept,
}

fn mode(p: &Projection, e: usize) -> &str {
    match p.field(e, "layout") {
        Some(Value::Str(s)) if p.kind(e) == "group" => s,
        _ => "",
    }
}
fn opt(p: &Projection, e: usize, field: &str) -> Option<f64> {
    p.field(e, field).and_then(Value::num)
}
fn word(p: &Projection, e: usize, field: &str, default: &'static str) -> String {
    p.text(e, field).unwrap_or_else(|| default.to_string())
}

impl<'a> Pass<'a> {
    fn number(&self, e: usize) -> usize {
        self.numbers.map_or(e, |n| n[e] as usize)
    }
    fn kids(&self, e: usize) -> &'a [usize] {
        self.kids.of(e)
    }
    /// A number worked out once and then remembered for as long as the entity stays as it is.
    fn once(&self, e: usize, at: impl Fn(&mut Known) -> &mut f64, work: impl FnOnce() -> f64) -> f64 {
        if self.numbers.is_none() {
            return work();
        }
        let u = self.number(e);
        let known = *at(&mut self.kept.known.borrow_mut()[u]);
        if !known.is_nan() {
            return known;
        }
        let x = work();
        *at(&mut self.kept.known.borrow_mut()[u]) = x;
        x
    }
    fn text_size(&self, e: usize, limit: Option<f64>) -> (f64, f64, Option<f64>) {
        let p = self.p;
        let (text, size) = (p.text(e, "text").unwrap_or_default(), p.num(e, "size", 16.0));
        let (mono, weight) = (Font::of(p, e), p.num(e, "weight", 400.0));
        let own = opt(p, e, "w").filter(|w| *w > 0.0);
        let breaking = p.edits[e];
        let (w, h) = self.m.text(&text, size, mono, weight, own, breaking);
        // `lines` is the most lines shown; what does not fit ends in an ellipsis, so the height stops there
        let most = opt(p, e, "lines").filter(|n| *n >= 1.0).map_or(f64::INFINITY, |n| n.floor() * size * 1.25);
        match (own, limit) {
            (Some(o), _) => (o.max(w.min(o)), h.min(most), Some(o)),
            (None, Some(l)) if w > l + 0.5 => {
                let (_, h2) = self.m.text(&text, size, mono, weight, Some(l), breaking);
                (l, h2.min(most), Some(l))
            }
            _ => (w, h.min(most), None),
        }
    }

    /// The size a member wants, given the width on offer (None: as wide as it likes).
    fn measure(&self, e: usize, offer: Option<f64>) -> (f64, f64) {
        if self.numbers.is_none() {
            return self.measure_now(e, offer);
        }
        let (u, key) = (self.number(e), offer.map_or(NO_OFFER, f64::to_bits));
        {
            let known = &self.kept.known.borrow()[u];
            if let Some(s) = known.sizes[..usize::from(known.count).min(6)].iter().find(|s| s.0 == key) {
                return (s.1, s.2);
            }
        }
        let (w, h) = self.measure_now(e, offer);
        let known = &mut self.kept.known.borrow_mut()[u];
        known.sizes[usize::from(known.count) % 6] = (key, w, h);
        // after the sixth the oldest is written over
        known.count = if known.count >= 11 { 6 } else { known.count + 1 };
        (w, h)
    }
    fn measure_now(&self, e: usize, offer: Option<f64>) -> (f64, f64) {
        let p = self.p;
        match p.kind(e) {
            "text" => {
                let (w, h, _) = self.text_size(e, offer);
                (w, h)
            }
            "line" => (p.num(e, "w", 0.0).abs(), p.num(e, "h", 0.0).abs()),
            "icon" => {
                let size = p.num(e, "size", 20.0);
                (size, size)
            }
            "path" | "dots" => {
                let (mut w, mut h) = (0.0f64, 0.0f64);
                if let Some(Value::List(points)) = p.field(e, "points") {
                    for pt in points.iter() {
                        if let Value::List(xy) = pt {
                            w = w.max(xy[0].num().unwrap_or(0.0));
                            h = h.max(xy[1].num().unwrap_or(0.0));
                        }
                    }
                }
                (opt(p, e, "w").unwrap_or(w), opt(p, e, "h").unwrap_or(h))
            }
            "group" => {
                let (fw, fh) = (opt(p, e, "w"), opt(p, e, "h"));
                let pad = p.num(e, "pad", 0.0);
                let gap = p.num(e, "gap", 0.0);
                let kids = self.kids(e);
                let inner = fw.or(offer).map(|w| (w - 2.0 * pad).max(0.0));
                let (cw, ch) = match mode(p, e) {
                    "column" => {
                        let sizes: Vec<(f64, f64)> = kids.iter().map(|&k| self.measure(k, inner)).collect();
                        (sizes.iter().map(|s| s.0).fold(0.0, f64::max), sizes.iter().map(|s| s.1).sum::<f64>() + gap * kids.len().saturating_sub(1) as f64)
                    }
                    "row" => {
                        let sizes: Vec<(f64, f64)> = self.row_widths(e, inner).into_iter().zip(kids).map(|(w, &k)| (w, self.measure(k, Some(w)).1)).collect();
                        (sizes.iter().map(|s| s.0).sum::<f64>() + gap * kids.len().saturating_sub(1) as f64, sizes.iter().map(|s| s.1).fold(0.0, f64::max))
                    }
                    "grid" => {
                        let cols = (p.num(e, "cols", 2.0) as usize).max(1);
                        let cell = match inner {
                            Some(w) => (w - gap * (cols - 1) as f64) / cols as f64,
                            None => kids.iter().map(|&k| self.measure(k, None).0).fold(0.0, f64::max),
                        };
                        let rows: Vec<f64> = kids.chunks(cols).map(|r| r.iter().map(|&k| self.measure(k, Some(cell)).1).fold(0.0, f64::max)).collect();
                        (cell * cols as f64 + gap * (cols - 1) as f64, rows.iter().sum::<f64>() + gap * rows.len().saturating_sub(1) as f64)
                    }
                    _ => {
                        // no layout: as large as what it holds, where its members put themselves
                        let mut ext = (0.0f64, 0.0f64);
                        for &k in kids {
                            let (w, h) = self.measure(k, None);
                            // text hangs from its anchor: right-aligned text ends at x, centred text straddles it
                            let reach = match (p.kind(k), p.text(k, "align").as_deref()) {
                                ("text", Some("right" | "end")) => 0.0,
                                ("text", Some("center")) => w / 2.0,
                                _ => w,
                            };
                            ext = (ext.0.max(p.num(k, "x", 0.0) + reach), ext.1.max(p.num(k, "y", 0.0) + h));
                        }
                        return (fw.unwrap_or(ext.0), fh.unwrap_or(ext.1));
                    }
                };
                // a scrolling group without a height of its own asks for little: its content scrolls instead
                let scrolls = p.field(e, "scroll").is_some_and(Value::truthy);
                (fw.unwrap_or(cw + 2.0 * pad), fh.unwrap_or(if scrolls { (ch + 2.0 * pad).min(200.0) } else { ch + 2.0 * pad }))
            }
            _ => (p.num(e, "w", 0.0), p.num(e, "h", 0.0)),
        }
    }

    /// The narrowest a member can be without breaking a word: its longest word for text; for a group, what its
    /// members need laid out its way, plus padding; a fixed width for anything that has one.
    /// With `hard`, the narrowest it can be at all: text gives way down to a couple of characters (a long word
    /// is then broken, or the text ends in an ellipsis when it has `lines`).
    fn min_width(&self, e: usize, hard: bool) -> f64 {
        self.once(e, |k| &mut k.narrowest[usize::from(hard)], || self.min_width_now(e, hard))
    }
    fn min_width_now(&self, e: usize, hard: bool) -> f64 {
        let p = self.p;
        if let Some(w) = opt(p, e, "w").filter(|w| *w > 0.0) {
            return w;
        }
        match p.kind(e) {
            "text" => {
                let (size, mono, weight) = (p.num(e, "size", 16.0), Font::of(p, e), p.num(e, "weight", 400.0));
                let word = p.text(e, "text").unwrap_or_default().split_whitespace().map(|word| self.m.text(word, size, mono, weight, None, false).0).fold(0.0, f64::max);
                // text that may end in an ellipsis gives way before a word anywhere is broken; a single short
                // word (a figure, an amount, a date, a status) is the last to be cut, since half of it says nothing
                let text = p.text(e, "text").unwrap_or_default();
                let figure = !text.trim().contains(' ') && text.trim().chars().count() <= 16 && text.chars().any(|c| c.is_ascii_digit());
                if hard || (opt(p, e, "lines").is_some_and(|n| n >= 1.0) && !figure) { word.min(size * 1.5) } else { word }
            }
            "group" => {
                let (pad, gap) = (p.num(e, "pad", 0.0), p.num(e, "gap", 0.0));
                let kids = self.kids(e);
                let inner = match mode(p, e) {
                    "row" => kids.iter().map(|&k| self.min_width(k, hard)).sum::<f64>() + gap * kids.len().saturating_sub(1) as f64,
                    "column" | "grid" => kids.iter().map(|&k| self.min_width(k, hard)).fold(0.0, f64::max),
                    _ => self.measure(e, None).0,
                };
                inner + 2.0 * pad
            }
            _ => self.measure(e, None).0,
        }
    }

    /// The least height a member can be given at this width before something in it is sliced: a scrolling
    /// group without a height of its own can give up nearly all of it (its content scrolls instead), and a
    /// group around one can give up what that one can. Anything else needs what it measures.
    fn min_height(&self, e: usize, w: f64) -> f64 {
        let p = self.p;
        let full = self.measure(e, Some(w)).1;
        if p.kind(e) != "group" || opt(p, e, "h").is_some() {
            return full;
        }
        let (pad, gap) = (p.num(e, "pad", 0.0), p.num(e, "gap", 0.0));
        let kids = self.kids(e);
        let inner = (w - 2.0 * pad).max(0.0);
        if p.field(e, "scroll").is_some_and(Value::truthy) {
            return full.min(48.0 + 2.0 * pad);
        }
        let least = match mode(p, e) {
            "column" => kids.iter().map(|&k| self.min_height(k, inner)).sum::<f64>() + gap * kids.len().saturating_sub(1) as f64,
            "row" => self.row_widths(e, Some(inner)).into_iter().zip(kids).map(|(cw, &k)| self.min_height(k, cw)).fold(0.0, f64::max),
            _ => return full,
        };
        (least + 2.0 * pad).min(full)
    }

    /// The width a member needs for the figures in it to be shown whole: a single short word that may end in
    /// an ellipsis (an amount, a count, a date, a status). Other text can wrap or shorten and needs nothing.
    fn figure_need(&self, e: usize) -> f64 {
        self.once(e, |k| &mut k.figure, || self.figure_need_now(e))
    }
    fn figure_need_now(&self, e: usize) -> f64 {
        let p = self.p;
        match p.kind(e) {
            "text" => {
                let text = p.text(e, "text").unwrap_or_default();
                let t = text.trim();
                if t.is_empty() || t.contains(' ') || t.chars().count() > 16 || p.edits[e] || !t.chars().any(|c| c.is_ascii_digit()) {
                    return 0.0;
                }
                self.m.text(t, p.num(e, "size", 16.0), Font::of(p, e), p.num(e, "weight", 400.0), None, false).0
            }
            "group" if opt(p, e, "w").is_none() => {
                let (pad, gap) = (p.num(e, "pad", 0.0), p.num(e, "gap", 0.0));
                let needs: Vec<f64> = self.kids(e).iter().map(|&k| self.figure_need(k)).collect();
                let inner = match mode(p, e) {
                    "row" => needs.iter().sum::<f64>() + gap * needs.iter().filter(|n| **n > 0.0).count().saturating_sub(1) as f64,
                    "column" => needs.iter().copied().fold(0.0, f64::max),
                    _ => 0.0,
                };
                if inner > 0.0 { inner + 2.0 * pad } else { 0.0 }
            }
            _ => 0.0,
        }
    }

    /// Widths of a row's members: what each wants, then leftover shared out by `grow`.
    fn row_widths(&self, e: usize, inner: Option<f64>) -> Vec<f64> {
        let p = self.p;
        let kids = self.kids(e);
        let mut widths: Vec<f64> = kids.iter().map(|&k| self.measure(k, None).0).collect();
        if let Some(room) = inner {
            let grow: Vec<f64> = kids.iter().map(|&k| p.num(k, "grow", 0.0).max(0.0)).collect();
            let total: f64 = grow.iter().sum();
            let gaps = p.num(e, "gap", 0.0) * kids.len().saturating_sub(1) as f64;
            if total > 0.0 {
                // members that grow start from nothing, so equal shares give equal widths
                let fixed: f64 = widths.iter().zip(&grow).filter(|(_, g)| **g == 0.0).map(|(w, _)| *w).sum();
                let spare = (room - gaps - fixed).max(0.0);
                // a share too small for what a member cannot give up (a figure, an amount, a word that must stay
                // whole) is raised to that, and the others share what is left
                let need: Vec<f64> = kids.iter().zip(&widths).map(|(&k, w)| self.figure_need(k).min(*w)).collect();
                let mut pinned = vec![false; kids.len()];
                for _ in 0..kids.len() {
                    let held: f64 = (0..kids.len()).filter(|&i| pinned[i]).map(|i| need[i]).sum();
                    let open: f64 = (0..kids.len()).filter(|&i| !pinned[i]).map(|i| grow[i]).sum();
                    let short = (0..kids.len()).find(|&i| grow[i] > 0.0 && !pinned[i] && open > 0.0 && (spare - held).max(0.0) * grow[i] / open < need[i] - 0.5);
                    match short {
                        Some(i) if held + need[i] <= spare => pinned[i] = true,
                        _ => break,
                    }
                }
                let held: f64 = (0..kids.len()).filter(|&i| pinned[i]).map(|i| need[i]).sum();
                let open: f64 = (0..kids.len()).filter(|&i| !pinned[i]).map(|i| grow[i]).sum();
                for (i, w) in widths.iter_mut().enumerate() {
                    if pinned[i] {
                        *w = need[i];
                    } else if grow[i] > 0.0 {
                        *w = (spare - held).max(0.0) * grow[i] / open.max(1e-9);
                    }
                }
            }
            // too wide for the room: members that can wrap (text, and groups holding text) give up width
            // in proportion to their size, never below a small minimum; fixed-size things keep theirs
            // first down to where no word breaks; if that is not enough, on down to a couple of characters,
            // so a long word is broken inside its box instead of running over what is beside it
            for hard in [false, true] {
                let over = widths.iter().sum::<f64>() + gaps - room;
                if over <= 0.5 {
                    break;
                }
                let floor: Vec<f64> = kids.iter().map(|&k| if matches!(p.kind(k), "text" | "group") { self.min_width(k, hard) } else { f64::INFINITY }).collect();
                let pool: f64 = widths.iter().zip(&floor).map(|(w, f)| (*w - f).max(0.0)).sum();
                if pool > 0.0 {
                    let take = over.min(pool);
                    for (w, f) in widths.iter_mut().zip(&floor) {
                        let room_to_give = (*w - f).max(0.0);
                        *w -= take * room_to_give / pool;
                    }
                }
            }
        }
        widths
    }

    /// The factor by which a member that cannot give up width is drawn smaller to fit `room`: only a group
    /// with no surface of its own (its box is not drawn, so only its content shrinks), and never below a
    /// third, where shrinking stops helping.
    fn shrinks(&self, k: usize, wants: f64, room: f64) -> Option<f64> {
        let p = self.p;
        // a column or a grid hands the question down to its members, so a chart inside a panel shrinks and the
        // panel's own text does not; a part placed with `use` shrinks as one piece, so its pieces stay aligned
        let unit = p.field(k, "of").is_some() || !matches!(mode(p, k), "column" | "grid");
        let plain = unit && p.kind(k) == "group" && !["fill", "color", "shadow", "scroll", "scale"].iter().any(|f| p.field(k, f).is_some());
        (plain && room > 8.0 && wants > room + 1.0 && self.is_graphic(k)).then(|| (room / wants).max(0.4))
    }

    /// Is this group a drawing (a chart, a plot, a diagram) and not interface? A drawing holds a path, dots, a
    /// line or an ellipse, or is a part placed with `use`, and nothing in it is pressed, typed into or dragged:
    /// controls drawn smaller would be too small to use, so those are left to be laid out again.
    fn is_graphic(&self, k: usize) -> bool {
        let p = self.p;
        let (mut drawn, mut stack) = (p.field(k, "of").is_some(), vec![k]);
        while let Some(e) = stack.pop() {
            if p.edits[e] || p.acts(e) || p.field(e, "drag").is_some() {
                return false;
            }
            drawn |= matches!(p.kind(e), "path" | "dots" | "line" | "ellipse");
            stack.extend(self.kids(e).iter().copied());
        }
        drawn
    }

    fn place(&mut self, e: usize, x: f64, y: f64, w: f64, h: f64) {
        let p = self.p;
        let u = self.number(e);
        self.kept.out[u] = Some([x, y, w, h]);
        // the same size as last time, and nothing in it has changed: everything inside is where it was
        if self.numbers.is_some() {
            let known = &mut self.kept.known.get_mut()[u];
            if known.placed == (w, h) {
                return;
            }
            known.placed = (w, h);
        }
        match p.kind(e) {
            "text" => self.kept.wrap[u] = self.text_size(e, Some(w)).2,
            "group" => {}
            _ => return,
        }
        let m = mode(p, e).to_string();
        if m.is_empty() || p.kind(e) != "group" {
            return;
        }
        let kids = self.kids(e);
        for &k in kids {
            let u = self.number(k);
            self.kept.fit[u] = 1.0;
            self.kept.most[u] = 0;
        }
        let (pad, gap) = (p.num(e, "pad", 0.0), p.num(e, "gap", 0.0));
        let (iw, ih) = ((w - 2.0 * pad).max(0.0), (h - 2.0 * pad).max(0.0));
        let align = word(p, e, "align", "stretch");
        let justify = word(p, e, "justify", "start");
        let cross = |room: f64, size: f64| match align.as_str() {
            "center" => ((room - size) / 2.0, size),
            "end" | "right" => (room - size, size),
            "stretch" => (0.0, room.max(size)),
            _ => (0.0, size),
        };
        // a member's own x and y nudge it from where the layout puts it
        let nudge = |k: usize| (p.num(k, "x", 0.0), p.num(k, "y", 0.0));
        match m.as_str() {
            "column" => {
                let mut sizes: Vec<(f64, f64)> = kids.iter().map(|&k| self.measure(k, Some(iw))).collect();
                let spare = ih - sizes.iter().map(|s| s.1).sum::<f64>() - gap * kids.len().saturating_sub(1) as f64;
                let grow: f64 = kids.iter().map(|&k| p.num(k, "grow", 0.0).max(0.0)).sum();
                if grow > 0.0 && spare > 0.0 {
                    for (s, &k) in sizes.iter_mut().zip(kids) {
                        s.1 += spare * p.num(k, "grow", 0.0).max(0.0) / grow;
                    }
                }
                // too tall for the room: members whose content scrolls give up height, so nothing is sliced
                // by the edge of the group or pushed out of the window
                if spare < -0.5 {
                    let floor: Vec<f64> = kids.iter().zip(&sizes).map(|(&k, s)| self.min_height(k, s.0.min(iw))).collect();
                    let pool: f64 = sizes.iter().zip(&floor).map(|(s, f)| (s.1 - f).max(0.0)).sum();
                    if pool > 0.0 {
                        let take = (-spare).min(pool);
                        for (s, f) in sizes.iter_mut().zip(&floor) {
                            s.1 -= take * (s.1 - f).max(0.0) / pool;
                        }
                    }
                }
                let (mut at, between) = lead(&justify, if grow > 0.0 { 0.0 } else { spare }, kids.len());
                for (&k, (cw, ch)) in kids.iter().zip(sizes) {
                    let (nx, ny) = nudge(k);
                    // fixed-size content wider than the column (a chart, a canvas, a drawing) is drawn smaller
                    if let Some(f) = self.shrinks(k, cw, iw) {
                        { let u = self.number(k); self.kept.fit[u] = f; }
                        self.place(k, pad + nx, pad + at + ny, cw, ch);
                        at += ch * f + gap + between;
                        continue;
                    }
                    // a member of a column is never wider than the column; text in it has already wrapped
                    let (dx, width) = cross(iw, cw.min(iw));
                    self.place(k, pad + dx + nx, pad + at + ny, width, ch);
                    at += ch + gap + between;
                }
            }
            "row" => {
                let widths = self.row_widths(e, Some(iw));
                let spare = iw - widths.iter().sum::<f64>() - gap * kids.len().saturating_sub(1) as f64;
                let (mut at, between) = lead(&justify, spare, kids.len());
                for (&k, cw) in kids.iter().zip(widths) {
                    let (nw, nh) = self.measure(k, Some(cw));
                    if let Some(f) = self.shrinks(k, nw, cw) {
                        let (nx, ny) = nudge(k);
                        { let u = self.number(k); self.kept.fit[u] = f; }
                        self.place(k, pad + at + nx, pad + ny, nw, nh);
                        at += cw + gap + between;
                        continue;
                    }
                    let mut ch = nh;
                    // text taller than a row of fixed height keeps to the lines that fit and ends in an ellipsis
                    if p.kind(k) == "text" && ch > ih + 0.5 && opt(p, e, "h").is_some() {
                        let line = p.num(k, "size", 16.0) * 1.25;
                        let fits = ((ih / line + 0.3).floor() as usize).max(1);
                        { let u = self.number(k); self.kept.most[u] = fits; }
                        ch = ch.min(fits as f64 * line);
                    }
                    // taller than the row: it is given the row's height if what is in it can scroll
                    if ch > ih + 0.5 {
                        ch = ch.min(ih.max(self.min_height(k, cw)));
                    }
                    let (dy, height) = cross(ih, ch);
                    let (nx, ny) = nudge(k);
                    self.place(k, pad + at + nx, pad + dy + ny, cw, height);
                    at += cw + gap + between;
                }
            }
            _ => {
                let cols = (p.num(e, "cols", 2.0) as usize).max(1);
                let cell = (iw - gap * (cols - 1) as f64) / cols as f64;
                let mut top = 0.0;
                for row in kids.chunks(cols) {
                    let rh = row.iter().map(|&k| self.measure(k, Some(cell)).1).fold(0.0, f64::max);
                    for (c, &k) in row.iter().enumerate() {
                        let (kw, kh) = self.measure(k, Some(cell));
                        let (dx, width) = cross(cell, kw.min(cell));
                        let (nx, ny) = nudge(k);
                        self.place(k, pad + c as f64 * (cell + gap) + dx + nx, pad + top + ny, width, if align == "stretch" { rh } else { kh });
                    }
                    top += rh + gap;
                }
            }
        }
    }
}

/// Where the first member starts along the main axis, and extra space between members.
fn lead(justify: &str, spare: f64, count: usize) -> (f64, f64) {
    let spare = spare.max(0.0);
    match justify {
        "center" => (spare / 2.0, 0.0),
        "end" => (spare, 0.0),
        "between" if count > 1 => (0.0, spare / (count - 1) as f64),
        _ => (0.0, 0.0),
    }
}

/// Runs layout over a projected space, from nothing.
pub(crate) fn arrange(p: &Projection, m: &dyn Measure) -> Kept {
    let mut kept = Kept::new(p.ids.len());
    run(Pass { p, m, kids: &Kids::new(p), numbers: None, kept: &mut kept });
    kept
}

/// Runs layout over a projected space again, knowing everything in `kept` still holds: only what was unsettled
/// is worked out.
pub(crate) fn rearrange(p: &Projection, m: &dyn Measure, kids: &Kids, numbers: &[u32], kept: &mut Kept) {
    run(Pass { p, m, kids, numbers: Some(numbers), kept });
}

fn run(mut pass: Pass) {
    let p = pass.p;
    for g in 0..p.ids.len() {
        if p.kind(g) != "group" {
            continue;
        }
        let top = !mode(p, g).is_empty() && !p.parent[g].is_some_and(|up| !mode(p, up).is_empty()) || p.floats(g);
        if top && !p.hidden(g) {
            let (w, h) = pass.measure(g, None);
            pass.place(g, p.num(g, "x", 0.0), p.num(g, "y", 0.0), w, h);
        }
    }
}
