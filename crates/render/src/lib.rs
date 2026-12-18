//! The visible projection. A space becomes a flat list of drawing commands in space
//! coordinates; a backend (CPU here, GPU in the viewer) paints them through a view transform.
//! Nothing here is canonical: the world is the entities, and this is one way of looking at them.
pub mod cpu;
pub mod text;

use kurbo::{Affine, BezPath, Ellipse, Line, Point, Rect, RoundedRect, Shape};
use medium_kernel::{Projection, Reject, Value, World, project_with};
pub use text::{Face, Fonts};

pub const FRAME: (f64, f64) = (900.0, 540.0);
pub type Rgba = [u8; 4];

#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Rgba),
    /// A colour that fades to transparent along a line; used for trails.
    Fade { from: Point, to: Point, color: Rgba },
    /// Colours spread evenly along a line.
    Linear { from: Point, to: Point, stops: Vec<Rgba> },
    /// A granted picture placed in a box; the painter looks its pixels up by name.
    Image(Box<Img>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Cover,
    Contain,
    Fill,
}

#[derive(Clone, Debug)]
pub struct Img {
    pub name: String,
    /// The box it fills, in the commands' coordinates.
    pub frame: Rect,
    pub fit: Fit,
    pub alpha: f64,
    /// Drawn instead while there are no pixels by that name.
    pub back: Rgba,
}

impl Img {
    /// Where a picture `w` by `h` pixels lands: the transform from its pixels to the commands' coordinates.
    pub fn placement(&self, w: u32, h: u32) -> Affine {
        let (fw, fh, iw, ih) = (self.frame.width(), self.frame.height(), w.max(1) as f64, h.max(1) as f64);
        let (kx, ky) = match self.fit {
            Fit::Fill => (fw / iw, fh / ih),
            Fit::Cover => {
                let k = (fw / iw).max(fh / ih);
                (k, k)
            }
            Fit::Contain => {
                let k = (fw / iw).min(fh / ih);
                (k, k)
            }
        };
        Affine::translate((self.frame.x0 + (fw - iw * kx) / 2.0, self.frame.y0 + (fh - ih * ky) / 2.0)) * Affine::scale_non_uniform(kx, ky)
    }
}

impl Paint {
    /// The same paint after the geometry it fills is moved by `a` (a scale and a translation).
    pub fn transformed(&self, a: Affine) -> Paint {
        match self {
            Paint::Solid(c) => Paint::Solid(*c),
            Paint::Fade { from, to, color } => Paint::Fade { from: a * *from, to: a * *to, color: *color },
            Paint::Linear { from, to, stops } => Paint::Linear { from: a * *from, to: a * *to, stops: stops.clone() },
            Paint::Image(i) => Paint::Image(Box::new(Img { frame: a.transform_rect_bbox(i.frame), ..(**i).clone() })),
        }
    }
}

/// A decoded picture: straight (not premultiplied) RGBA, row by row.
#[derive(Clone, Debug)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub rgba: std::sync::Arc<Vec<u8>>,
}
pub type Pictures = std::collections::HashMap<String, Picture>;

/// Decodes a PNG into RGBA. None for anything that is not a PNG this can read, or larger than 4096 pixels a side.
pub fn decode_png(bytes: &[u8]) -> Option<Picture> {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().ok()?;
    let (w, h) = (r.info().width, r.info().height);
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        _ => return None,
    };
    (rgba.len() == (w * h * 4) as usize).then(|| Picture { w, h, rgba: std::sync::Arc::new(rgba) })
}

#[derive(Clone, Debug)]
pub struct Item {
    /// "space/entity" for anything that came from the world; empty for overlays.
    pub source: String,
    pub path: BezPath,
    pub fill: Option<Paint>,
    pub stroke: Option<(Paint, f64)>,
    /// Dash and gap length of the stroke; 0 for a solid line.
    pub dash: f64,
    pub bounds: Rect,
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Draw(Item),
    /// A soft shadow under a rounded box.
    Shadow { rect: Rect, radius: f64, blur: f64, color: Rgba },
    PushClip(BezPath),
    PopClip,
    /// A clip around part of one space (a scrolling group's window): painted like PushClip, but what is
    /// inside it can still be pointed at.
    Clip(BezPath),
    Unclip,
}

pub trait Painter {
    fn fill(&mut self, path: &BezPath, paint: &Paint);
    fn stroke(&mut self, path: &BezPath, paint: &Paint, width: f64);
    fn dashed(&mut self, path: &BezPath, paint: &Paint, width: f64, dash: f64) {
        let _ = dash;
        self.stroke(path, paint, width);
    }
    fn shadow(&mut self, _rect: Rect, _radius: f64, _blur: f64, _color: Rgba) {}
    fn push_clip(&mut self, path: &BezPath);
    fn pop_clip(&mut self);
}

/// Paints commands, skipping whatever lies wholly outside `visible` (in the commands' coordinates).
pub fn paint(cmds: &[Cmd], visible: Rect, p: &mut dyn Painter) -> usize {
    paint_with(cmds, visible, p, &|_| 1.0)
}

fn faded(p: &Paint, a: f64) -> Paint {
    let f = |c: Rgba| [c[0], c[1], c[2], (c[3] as f64 * a) as u8];
    match p {
        Paint::Solid(c) => Paint::Solid(f(*c)),
        Paint::Fade { from, to, color } => Paint::Fade { from: *from, to: *to, color: f(*color) },
        Paint::Linear { from, to, stops } => Paint::Linear { from: *from, to: *to, stops: stops.iter().map(|c| f(*c)).collect() },
        Paint::Image(i) => Paint::Image(Box::new(Img { alpha: i.alpha * a, back: f(i.back), ..(**i).clone() })),
    }
}

/// As `paint`, with an opacity per world entity ("space/entity"), for things that are arriving or leaving.
pub fn paint_with(cmds: &[Cmd], visible: Rect, p: &mut dyn Painter, opacity: &dyn Fn(&str) -> f64) -> usize {
    let mut drawn = 0;
    for c in cmds {
        match c {
            Cmd::Draw(i) => {
                if i.bounds.x1 < visible.x0 || i.bounds.x0 > visible.x1 || i.bounds.y1 < visible.y0 || i.bounds.y0 > visible.y1 {
                    continue;
                }
                let a = if i.source.is_empty() { 1.0 } else { opacity(&i.source).clamp(0.0, 1.0) };
                if a <= 0.004 {
                    continue;
                }
                if let Some(f) = &i.fill {
                    if a < 1.0 { p.fill(&i.path, &faded(f, a)) } else { p.fill(&i.path, f) }
                }
                if let Some((s, w)) = &i.stroke {
                    let s = if a < 1.0 { faded(s, a) } else { s.clone() };
                    if i.dash > 0.0 { p.dashed(&i.path, &s, *w, i.dash) } else { p.stroke(&i.path, &s, *w) }
                }
                drawn += 1;
            }
            Cmd::Shadow { rect, radius, blur, color } => {
                if !(rect.x1 + blur * 3.0 < visible.x0 || rect.x0 - blur * 3.0 > visible.x1 || rect.y1 + blur * 3.0 < visible.y0 || rect.y0 - blur * 3.0 > visible.y1) {
                    p.shadow(*rect, *radius, *blur, *color);
                }
            }
            Cmd::PushClip(path) | Cmd::Clip(path) => p.push_clip(path),
            Cmd::PopClip | Cmd::Unclip => p.pop_clip(),
        }
    }
    drawn
}

/// An icon's outline on a 24-unit grid, and whether it is filled (a Lineicon) or stroked (a Lucide line).
/// Filled icons are made to fill by the nonzero rule: a path meant for even-odd has the holes inside it turned
/// the other way, so a ring stays a ring.
pub fn icon(name: &str) -> Option<(BezPath, bool)> {
    let style = medium_kernel::icons::style(name)?;
    let data = medium_kernel::icons::get(name)?;
    let mut path = BezPath::new();
    let Some(grid) = style.strip_prefix('f') else {
        for part in data.split('|') {
            if let Ok(sub) = BezPath::from_svg(part) {
                path.extend(sub.elements().iter().copied());
            }
        }
        return Some((path, false));
    };
    let mirrored = grid.ends_with('h');
    let (gw, gh) = grid.trim_end_matches('h').split_once('x').map(|(w, h)| (w.parse::<f64>().unwrap_or(24.0), h.parse::<f64>().unwrap_or(24.0))).unwrap_or((24.0, 24.0));
    let k = 24.0 / gw.max(gh);
    let mut place = Affine::translate(((24.0 - gw * k) / 2.0, (24.0 - gh * k) / 2.0)) * Affine::scale(k);
    if mirrored {
        place = place * Affine::new([-1.0, 0.0, 0.0, 1.0, gw, 0.0]);
    }
    for part in data.split('|') {
        let (odd, d) = match part.strip_prefix('!') { Some(d) => (true, d), None => (false, part) };
        let Ok(whole) = BezPath::from_svg(d) else { continue };
        if !odd {
            path.extend(whole.elements().iter().copied());
            continue;
        }
        // each closed piece, turned so that its depth inside the others decides whether it fills or cuts
        let mut pieces: Vec<BezPath> = vec![];
        for el in whole.elements() {
            if matches!(el, kurbo::PathEl::MoveTo(_)) || pieces.is_empty() {
                pieces.push(BezPath::new());
            }
            if let Some(p) = pieces.last_mut() {
                p.push(*el);
            }
        }
        for (i, piece) in pieces.iter().enumerate() {
            let start = piece.elements().first().and_then(|e| e.end_point()).unwrap_or_default();
            let depth = pieces.iter().enumerate().filter(|(j, other)| *j != i && other.winding(start) != 0).count();
            let wanted = if depth % 2 == 0 { 1.0 } else { -1.0 };
            let turned = if piece.area() * wanted < 0.0 { piece.reverse_subpaths() } else { piece.clone() };
            path.extend(turned.elements().iter().copied());
        }
    }
    Some((place * path, true))
}

pub fn hex(s: &str, opacity: f64) -> Rgba {
    let b = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255);
    let a = if s.len() == 9 { b(7) } else { 255 };
    [b(1), b(3), b(5), (a as f64 * opacity.clamp(0.0, 1.0)).round() as u8]
}

/// A colour from the world's own theme: the zero-argument library function `name`, if it yields one.
/// A colour from a space's own theme override (a state named theme.<name>), else the world's theme.
pub fn theme_in(world: &World, space: &str, name: &str, fallback: &str) -> Rgba {
    let own = world.space(space).ok().and_then(|n| n.get(&format!("theme.{name}"))).and_then(|n| n["value"].as_str()).filter(|s| (s.len() == 7 || s.len() == 9) && s.starts_with('#'));
    match own {
        Some(s) => hex(s, 1.0),
        None => theme(world, name, fallback),
    }
}

pub fn theme(world: &World, name: &str, fallback: &str) -> Rgba {
    match medium_kernel::call_function(&world.library, name, &[]) {
        Some(Value::Str(s)) if (s.len() == 7 || s.len() == 9) && s.starts_with('#') => hex(&s, 1.0),
        _ => hex(fallback, 1.0),
    }
}

/// The light counterpart of a theme colour. The starter palette has chosen counterparts; any other colour
/// keeps its hue: greys trade places with their opposite, and colours darken enough to read on a light field.
pub fn light_of(name: &str, dark: &str) -> String {
    const CHOSEN: &[(&str, &str, &str)] = &[
        // Meridian tuned to Tribe's tokens: Night and its Paper
        ("bg", "#06141b", "#fafaf8"), ("surface", "#0b1c24", "#f4f4f2"), ("raised", "#11252e", "#ebebe2"), ("line", "#1b2f39", "#e2e1d9"), ("track", "#243841", "#c7bdb2"), ("ink", "#fafaf8", "#06141b"), ("ink2", "#a3afb5", "#4f5b61"), ("ink3", "#6b7a82", "#8a8276"), ("accent", "#ff7c0f", "#d9620a"), ("blue", "#65d9ee", "#0a87ad"), ("coral", "#f2846f", "#b93a26"), ("good", "#5fcfa6", "#1d7a55"), ("warn", "#fede59", "#7c6503"),
        // Meridian as first drawn
        ("bg", "#0a151b", "#faf9f7"), ("surface", "#111e25", "#f2efeb"), ("raised", "#182731", "#e9e4dd"), ("line", "#24343d", "#ddd6ce"), ("track", "#2c3d47", "#d3cbc1"), ("ink", "#e6e9ea", "#0a151b"), ("ink2", "#8d979c", "#5c6266"), ("ink3", "#66737a", "#8a8178"), ("accent", "#f25c1f", "#c2440f"), ("blue", "#6e9bf7", "#2e6bea"), ("coral", "#f2846f", "#b93a26"), ("good", "#5fcfa6", "#1d7a55"), ("warn", "#f0d64a", "#8f6a00"),
        // the starter palette before it
        ("bg", "#1f1f1e", "#f4f3ef"), ("surface", "#292927", "#ffffff"), ("raised", "#33332f", "#eceae4"), ("line", "#ffffff14", "#1c1b191f"),
        ("ink", "#f3f2ee", "#1c1b19"), ("ink2", "#f3f2eea8", "#1c1b19b8"), ("ink3", "#f3f2ee75", "#1c1b1985"),
        ("accent", "#d9805f", "#c2613d"), ("blue", "#7aa7e8", "#2f6bc9"), ("coral", "#e8806f", "#cc4a37"), ("good", "#6cc59a", "#23875a"), ("warn", "#e3b35a", "#a8730f"),
    ];
    if let Some(c) = CHOSEN.iter().find(|c| c.0 == name && c.1.eq_ignore_ascii_case(dark)) {
        return c.2.to_string();
    }
    let [r, g, b, a] = hex(dark, 1.0);
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let s = if max == min { 0.0 } else { (max - min) / (1.0 - (2.0 * l - 1.0).abs()) };
    let h = if max == min { 0.0 } else if max == r { ((g - b) / (max - min)).rem_euclid(6.0) } else if max == g { (b - r) / (max - min) + 2.0 } else { (r - g) / (max - min) + 4.0 };
    // a grey goes to the other end of the scale (never quite pure white or black); a colour only darkens
    let l2 = if s < 0.25 { (1.0 - l).clamp(0.1, 0.97) } else { l.min(0.46) };
    let c = (1.0 - (2.0 * l2 - 1.0).abs()) * s;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r1, g1, b1) = match h as u8 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    let m = l2 - c / 2.0;
    let u = |v: f64| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    if a == 255 { format!("#{:02x}{:02x}{:02x}", u(r1), u(g1), u(b1)) } else { format!("#{:02x}{:02x}{:02x}{:02x}", u(r1), u(g1), u(b1), a) }
}

/// Turns a world's theme light, in this copy only: every library function that takes nothing and is a
/// plain colour becomes its light counterpart, and so does every space's own override (theme.<name>).
/// Everything built from the theme follows; a colour written out by hand in an app is left as its author chose.
pub fn lighten(world: &mut World) {
    use serde_json::{Map, Value as J};
    use std::sync::Arc;
    /// What was last turned light, with what it was before: a world is turned light again after every change, and most
    /// of it is the same each time.
    #[derive(Default)]
    struct Lit {
        library: Option<(Arc<Map<String, J>>, Arc<Map<String, J>>)>,
        spaces: std::collections::HashMap<String, (Arc<J>, Arc<J>)>,
    }
    thread_local! {
        static LIT: std::cell::RefCell<Lit> = std::cell::RefCell::new(Lit::default());
    }
    let is_hex = |s: &str| (s.len() == 7 || s.len() == 9) && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit());
    LIT.with(|lit| {
        let mut lit = lit.borrow_mut();
        match &lit.library {
            Some((dark, light)) if Arc::ptr_eq(dark, &world.library) || *dark == world.library => world.library = light.clone(),
            _ => {
                let dark = world.library.clone();
                for (name, entry) in Arc::make_mut(&mut world.library).iter_mut() {
                    if entry["type"] == "function" && entry["params"].as_array().is_some_and(|p| p.is_empty()) {
                        if let Some(dark) = entry["body"].as_str().filter(|s| is_hex(s)).map(str::to_string) {
                            entry["body"] = J::String(light_of(name, &dark));
                        }
                    }
                }
                lit.library = Some((dark, world.library.clone()));
            }
        }
        let own: Vec<String> = world.spaces.iter().filter(|(_, s)| s.as_object().is_some_and(|m| m.keys().any(|k| k.starts_with("theme.")))).map(|(k, _)| k.clone()).collect();
        lit.spaces.retain(|k, _| own.contains(k));
        for name in own {
            let Some(dark) = world.spaces.held(&name).cloned() else { continue };
            if let Some((_, light)) = lit.spaces.get(&name).filter(|l| Arc::ptr_eq(&l.0, &dark)) {
                world.spaces.hold(&name, light.clone());
                continue;
            }
            for (id, node) in world.spaces[name.as_str()].as_object_mut().into_iter().flat_map(|m| m.iter_mut()) {
                if let Some(colour) = id.strip_prefix("theme.") {
                    if let Some(dark) = node["value"].as_str().filter(|s| is_hex(s)).map(str::to_string) {
                        node["value"] = J::String(light_of(colour, &dark));
                    }
                }
            }
            if let Some(light) = world.spaces.held(&name) {
                lit.spaces.insert(name, (dark, light.clone()));
            }
        }
    });
}

fn item(source: &str, path: BezPath, fill: Option<Rgba>, stroke: Option<(Rgba, f64)>) -> Cmd {
    let pad = stroke.map_or(0.0, |s| s.1 / 2.0 + 0.5);
    let bounds = path.bounding_box().inflate(pad, pad);
    // a fully transparent shape draws nothing but is still there: it can be hovered, clicked and dragged
    Cmd::Draw(Item { source: source.to_string(), path, fill: fill.filter(|c| c[3] > 0).map(Paint::Solid), stroke: stroke.filter(|s| s.0[3] > 0).map(|(c, w)| (Paint::Solid(c), w)), dash: 0.0, bounds })
}

fn alpha_of(c: Rgba, o: f64) -> Rgba {
    [c[0], c[1], c[2], (c[3] as f64 * o.clamp(0.0, 1.0)).round() as u8]
}

/// What everything directly inside a group shares: where it stands, how faint it is, and what it is seen through.
#[derive(Clone, Copy)]
struct Inside {
    hidden: bool,
    /// Scale, then offset, of the group's own coordinates in the space.
    place: (f64, f64, f64),
    opacity: f64,
    /// The nearest scrolling group and its box, and what all the scrolling groups around leave to see.
    scroller: Option<(usize, [f64; 4])>,
    window: Option<Rect>,
    /// In a popover, or in something inside one.
    floats: bool,
}
impl Inside {
    const SPACE: Inside = Inside { hidden: false, place: (1.0, 0.0, 0.0), opacity: 1.0, scroller: None, window: None, floats: false };
    /// As seen by a member that may itself be a popover: it leaves its place and whatever scrolls around it.
    fn of(mut self, floats: bool) -> Inside {
        if floats {
            self = Inside { hidden: self.hidden, opacity: self.opacity, floats: true, ..Inside::SPACE };
        }
        self
    }
}
/// Works out `Inside` once per group.
struct Nest {
    seen: Vec<Inside>,
    /// By entity: where in `seen`, from 1.
    at: Vec<u32>,
}
impl Nest {
    fn within(&mut self, p: &Projection, g: Option<usize>, depth: usize) -> Inside {
        let Some(g) = g.filter(|_| depth < 66) else { return Inside::SPACE };
        if self.at[g] > 0 {
            return self.seen[self.at[g] as usize - 1];
        }
        let mut i = self.within(p, p.parent[g], depth + 1).of(p.floats(g));
        let (s, ox, oy) = i.place;
        let (x, y, w, h) = p.geom(g);
        if p.field(g, "scroll").is_some_and(Value::truthy) {
            let b = Rect::new(ox + x * s, oy + y * s, ox + (x + w) * s, oy + (y + h) * s);
            i.scroller = p.bounds(g).map(|b| (g, b));
            if i.scroller.is_some() {
                i.window = Some(i.window.map_or(b, |w| w.intersect(b)));
            }
        }
        let own = p.num(g, "scale", 1.0) * p.fit.get(g).copied().unwrap_or(1.0);
        i.place = (s * own, ox + x * s, oy + (y - p.offsets.get(&g).copied().unwrap_or(0.0) * own) * s);
        i.opacity *= p.num(g, "opacity", 1.0);
        i.hidden |= p.field(g, "show").is_some_and(|v| !v.truthy());
        self.seen.push(i);
        self.at[g] = self.seen.len() as u32;
        i
    }
}

/// Whether something laid out in a scrolling group is so far outside its window that none of it can show, nor count as
/// content running on past the edge. Only for kinds that stay in their box.
fn out_of_sight(p: &Projection, e: usize, kind: &str, i: &Inside) -> bool {
    #[cfg(test)]
    if tests::DRAW_ALL.with(std::cell::Cell::get) {
        return false;
    }
    let (Some(w), Some((_, own)), Some(l)) = (i.window, i.scroller, p.layout[e]) else { return false };
    if !matches!(kind, "text" | "rect" | "group" | "icon" | "image" | "ellipse") {
        return false;
    }
    let (s, _, oy) = i.place;
    // an outline reaches past the box by half its width, at most 32
    let reach = 18.0 * s;
    let top = oy + l[1] * s;
    if top - reach > w.y1.max(own[3] + 40.0) {
        return true;
    }
    let edge = w.y0.min(own[1] - 40.0);
    let bottom = top + l[3].max(0.0) * s + reach;
    if bottom >= edge {
        return false;
    }
    match kind {
        // the text as drawn may take a line more than the text as laid out
        "text" => {
            let lines = p.field(e, "text").map_or(1, |t| match t { Value::Str(t) => t.bytes().filter(|b| *b == b'\n').count() + 1, _ => 1 });
            top + l[3].max(p.num(e, "size", 16.0) * 1.25 * lines as f64) * s + p.num(e, "size", 16.0) * 1.25 * s + reach < edge
        }
        "icon" => top + p.num(e, "size", 20.0) * s + reach < edge,
        _ => bottom + p.num(e, "shadow", 0.0) * s < edge,
    }
}

/// Drawing commands for one space. Portals are followed `depth` levels down.
pub fn commands(world: &World, space: &str, time: f64, fonts: &Fonts, depth: u8) -> Result<Vec<Cmd>, Reject> {
    let p = project_with(world.space(space)?, &world.library, time, fonts)?;
    Ok(commands_for(world, space, &p, time, fonts, depth, 1.0))
}

/// A miniature's drawing commands as last made on this thread, with what they were made from.
struct Mini {
    nodes: std::sync::Arc<serde_json::Value>,
    library: std::sync::Arc<serde_json::Map<String, serde_json::Value>>,
    /// The clock value they were made at, when the space reads the clock.
    time: Option<f64>,
    cmds: std::rc::Rc<Vec<Cmd>>,
}

thread_local! {
    static MINIS: std::cell::RefCell<std::collections::HashMap<(String, u8), Mini>> = std::cell::RefCell::new(Default::default());
}

/// A space's drawing commands at rest, for a portal's miniature. A space that holds portals draws eleven
/// others on every rebuild, and they change only when their own entities do: the last result is kept per
/// space and reused while its entities and the library are the same. A space with portals of its own that
/// would be drawn is never kept, since it depends on further spaces.
fn miniature(world: &World, space: &str, time: f64, fonts: &Fonts, depth: u8) -> Option<std::rc::Rc<Vec<Cmd>>> {
    let nodes = world.space(space).ok()?;
    let held = world.spaces.held(space)?;
    let key = (space.to_string(), depth);
    let hit = MINIS.with(|m| m.borrow().get(&key).filter(|c| c.time.is_none_or(|t| t == time) && c.nodes == *held && c.library == world.library).map(|c| c.cmds.clone()));
    if hit.is_some() {
        return hit;
    }
    let p = project_with(nodes, &world.library, time, fonts).ok()?;
    let cmds = std::rc::Rc::new(commands_for(world, space, &p, time, fonts, depth, 1.0));
    let nested = depth > 0 && nodes.values().any(|n| n["kind"] == "portal");
    if !nested {
        MINIS.with(|m| m.borrow_mut().insert(key, Mini { nodes: held.clone(), library: world.library.clone(), time: p.uses_time.then_some(time), cmds: cmds.clone() }));
    }
    Some(cmds)
}

/// As `commands`, as a window of a given size would show it, with the pointer over `amb.hover`.
pub fn commands_in(world: &World, space: &str, time: f64, fonts: &Fonts, depth: u8, amb: &medium_kernel::Ambient) -> Result<(Vec<Cmd>, bool), Reject> {
    let p = medium_kernel::project_in(world.space(space)?, &world.library, time, fonts, amb)?;
    Ok((commands_for(world, space, &p, time, fonts, depth, 1.0), p.uses_window))
}

/// A stable pseudo-random number in 0..1 for dot `i` of a figure, so an assembly looks the same each frame.
fn scatter(i: usize, salt: u64) -> f64 {
    let mut h = (i as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ salt.wrapping_mul(0xD1B54A32D192ED03);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    h ^= h >> 32;
    (h % 10_000) as f64 / 10_000.0
}

/// `settle` runs from 0 to 1 as a space comes into view: dot figures assemble from a scattered cloud. 1 is at rest.
pub fn commands_for(world: &World, space: &str, p: &Projection, time: f64, fonts: &Fonts, depth: u8, settle: f64) -> Vec<Cmd> {
    // A relationship is drawn just beneath whichever of its two ends was declared first, so it passes
    // under anything laid over that end instead of across it.
    let mut under: std::collections::HashMap<usize, Vec<Cmd>> = Default::default();
    let mut all: Vec<(usize, Vec<Cmd>)> = vec![];
    let mut nest = Nest { seen: vec![], at: vec![0; p.ids.len()] };
    // popovers and what they hold are drawn after everything else, so they sit on top and are pointed at first
    let mut above: Vec<Cmd> = vec![];
    // scrolling groups whose content runs on past their top or bottom edge: [top, bottom]
    let mut runs_on: Vec<(usize, [bool; 2])> = vec![];
    for e in 0..p.ids.len() {
        let mut out: Vec<Cmd> = vec![];
        let mut beneath: Option<usize> = None;
        let kind = p.kind(e);
        if kind == "state" {
            continue;
        }
        let inside = nest.within(p, p.parent[e], 0).of(p.floats(e));
        if inside.hidden || out_of_sight(p, e, kind, &inside) || p.field(e, "show").is_some_and(|v| !v.truthy()) {
            continue;
        }
        // a fault in geometry means there is nothing sensible to draw; a fault in text is drawn as its message
        if p.rows[e].iter().any(|(k, v)| v.is_fault() && !matches!(*k, "text" | "value" | "label")) {
            continue;
        }
        let source = format!("{space}/{}", p.ids[e]);
        let (s, ox, oy) = inside.place;
        let place = Affine::translate((ox, oy)) * Affine::scale(s);
        let o = inside.opacity * p.num(e, "opacity", 1.0);
        let color = |field: &str, default: &str| hex(&p.text(e, field).unwrap_or_else(|| default.to_string()), o);
        let has_fill = p.field(e, "fill").is_some();
        let (x, y, w, h) = p.geom(e);
        let width = p.num(e, "width", if kind == "line" || kind == "link" || kind == "path" { 1.0 } else { 1.5 }) * s;
        // a gradient across the shape's own box, replacing its flat fill
        let shaded = |mut cmd: Cmd| -> Cmd {
            if let (Cmd::Draw(i), Some(Value::List(stops))) = (&mut cmd, p.field(e, "shade")) {
                let b = i.path.bounding_box();
                let a = p.num(e, "angle", 90.0).to_radians();
                let (cx, cy, half) = (b.center().x, b.center().y, (b.width() * a.cos().abs() + b.height() * a.sin().abs()) / 2.0);
                let stops: Vec<Rgba> = stops.iter().map(|c| hex(&c.text(), o)).collect();
                i.fill = Some(Paint::Linear { from: Point::new(cx - a.cos() * half, cy - a.sin() * half), to: Point::new(cx + a.cos() * half, cy + a.sin() * half), stops });
            }
            cmd
        };
        let outline = |shape: BezPath| -> Cmd {
            if p.field(e, "shade").is_some() && !has_fill {
                // shaded: the colour, when given, is the outline
                return shaded(item(&source, place * shape, Some([0, 0, 0, 255]), p.field(e, "color").map(|_| (color("color", "#ffffff"), width))));
            }
            if has_fill {
                // filled: the colour, when given, is the outline
                item(&source, place * shape, Some(color("fill", "#ffffff")), p.field(e, "color").map(|_| (color("color", "#ffffff"), width)))
            } else {
                item(&source, place * shape, Some(color("color", "#ffffff")), None)
            }
        };
        match kind {
            // a group that has a fill or a colour is a panel behind its members
            "group" => {
                if (has_fill || p.field(e, "color").is_some() || p.field(e, "shade").is_some()) && w > 0.0 && h > 0.0 {
                    let blur = p.num(e, "shadow", 0.0) * s;
                    if blur > 0.0 {
                        out.push(Cmd::Shadow { rect: place.transform_rect_bbox(Rect::new(x, y + blur * 0.35 / s, x + w, y + h + blur * 0.35 / s)), radius: p.num(e, "radius", 0.0) * s, blur, color: [0, 0, 0, (130.0 * o) as u8] });
                    }
                    out.push(outline(RoundedRect::new(x, y, x + w, y + h, p.num(e, "radius", 0.0).min(w / 2.0).min(h / 2.0)).to_path(0.05)));
                }
            }
            "rect" => {
                let blur = p.num(e, "shadow", 0.0) * s;
                if blur > 0.0 {
                    out.push(Cmd::Shadow { rect: place.transform_rect_bbox(Rect::new(x, y + blur * 0.35 / s, x + w, y + h + blur * 0.35 / s)), radius: p.num(e, "radius", 0.0) * s, blur, color: [0, 0, 0, (130.0 * o) as u8] });
                }
                out.push(outline(RoundedRect::new(x, y, x + w, y + h, p.num(e, "radius", 0.0).min(w / 2.0).min(h / 2.0)).to_path(0.05)))
            }
            "icon" => {
                let size = p.num(e, "size", 20.0);
                let k = size / 24.0;
                let (path, filled) = p.text(e, "name").and_then(|n| icon(&n)).unwrap_or_default();
                let at = place * Affine::translate((x, y)) * Affine::scale(k);
                // a Lineicon is a filled outline; a stroked one is drawn at the same weight, 1.5 on the grid
                let mut cmd = if filled { item(&source, at * path, Some(color("color", "#ffffff")), None) } else { item(&source, at * path, None, Some((color("color", "#ffffff"), p.num(e, "width", 1.5) * k * s))) };
                if let Cmd::Draw(i) = &mut cmd {
                    // pointed at by its whole square, not only its strokes
                    i.bounds = place.transform_rect_bbox(Rect::new(x, y, x + size, y + size));
                }
                out.push(cmd);
            }
            "image" => {
                let frame = Rect::new(x, y, x + w, y + h);
                let r = p.num(e, "radius", 0.0).min(w / 2.0).min(h / 2.0);
                let fit = match p.text(e, "fit").as_deref() { Some("contain") => Fit::Contain, Some("fill") => Fit::Fill, _ => Fit::Cover };
                let back = alpha_of(theme(world, "line", "#2a3833"), o);
                let img = Img { name: p.text(e, "src").unwrap_or_default(), frame: place.transform_rect_bbox(frame), fit, alpha: o, back };
                let path = place * RoundedRect::new(x, y, x + w, y + h, r).to_path(0.05);
                let bounds = path.bounding_box();
                out.push(Cmd::Draw(Item { source: source.clone(), path, fill: Some(Paint::Image(Box::new(img))), stroke: None, dash: 0.0, bounds }));
            }
            "ellipse" => out.push(outline(Ellipse::new((x + w / 2.0, y + h / 2.0), (w / 2.0, h / 2.0), 0.0).to_path(0.05))),
            "line" => {
                let mut cmd = item(&source, place * Line::new((x, y), (x + w, y + h)).to_path(0.1), None, Some((color("color", "#ffffff"), width)));
                if let Cmd::Draw(i) = &mut cmd {
                    i.dash = p.num(e, "dash", 0.0) * s;
                }
                out.push(cmd);
            }
            "path" => {
                let mut path = BezPath::new();
                let pts: Vec<Point> = match p.field(e, "points") {
                    Some(Value::List(points)) => points.iter().filter_map(|pt| match pt {
                        Value::List(xy) => Some(Point::new(x + xy[0].num().unwrap_or(0.0), y + xy[1].num().unwrap_or(0.0))),
                        _ => None,
                    }).collect(),
                    _ => vec![],
                };
                let smooth = matches!(p.field(e, "smooth"), Some(Value::Bool(true))) && pts.len() > 2;
                for (i, q) in pts.iter().enumerate() {
                    if i == 0 {
                        path.move_to(*q);
                    } else if smooth {
                        // a curve through every point: Catmull-Rom, written as cubic Béziers
                        let (p0, p1, p2, p3) = (pts[i.saturating_sub(2)], pts[i - 1], *q, pts[(i + 1).min(pts.len() - 1)]);
                        path.curve_to(p1 + (p2 - p0) / 6.0, p2 - (p3 - p1) / 6.0, p2);
                    } else {
                        path.line_to(*q);
                    }
                }
                if matches!(p.field(e, "closed"), Some(Value::Bool(true))) {
                    path.close_path();
                }
                let shade = p.field(e, "shade").is_some();
                // with a baseline, the fill runs from the line down to it and only the line itself is stroked
                let floor = p.field(e, "baseline").and_then(Value::num).filter(|_| (has_fill || shade) && pts.len() > 1);
                if let Some(base) = floor {
                    let mut area = path.clone();
                    area.line_to((pts[pts.len() - 1].x, y + base));
                    area.line_to((pts[0].x, y + base));
                    area.close_path();
                    let under = item(&source, place * area, Some(color("fill", "#ffffff")), None);
                    out.push(if shade { shaded(under) } else { under });
                }
                let mut cmd = item(&source, place * path, ((has_fill || shade) && floor.is_none()).then(|| color("fill", "#ffffff")), Some((color("color", "#ffffff"), width)));
                if shade && floor.is_none() {
                    cmd = shaded(cmd);
                }
                if let Cmd::Draw(i) = &mut cmd {
                    i.dash = p.num(e, "dash", 0.0) * s;
                }
                out.push(cmd);
            }
            "dots" => {
                let side = p.num(e, "size", 3.0);
                let ease = 1.0 - (1.0 - settle.clamp(0.0, 1.0)).powi(3);
                let mut path = BezPath::new();
                if let Some(Value::List(points)) = p.field(e, "points") {
                    for (i, pt) in points.iter().enumerate() {
                        let Value::List(xy) = pt else { continue };
                        let (mut px, mut py) = (x + xy[0].num().unwrap_or(0.0), y + xy[1].num().unwrap_or(0.0));
                        if ease < 1.0 {
                            // not yet at rest: late dots have not appeared, the rest are still drifting in
                            if scatter(i, 1) > ease * 1.25 {
                                continue;
                            }
                            let (angle, far) = (scatter(i, 2) * std::f64::consts::TAU, 30.0 + 150.0 * scatter(i, 3));
                            px += angle.cos() * far * (1.0 - ease);
                            py += angle.sin() * far * (1.0 - ease);
                        }
                        path.extend(Rect::new(px - side / 2.0, py - side / 2.0, px + side / 2.0, py + side / 2.0).path_elements(0.1));
                    }
                }
                out.push(item(&source, place * path, Some(color("color", "#ffffff")), None));
            }
            "link" => {
                let ends = p.text(e, "from").and_then(|a| p.centre_of(&a)).zip(p.text(e, "to").and_then(|b| p.centre_of(&b)));
                beneath = p.text(e, "from").and_then(|i| p.index.get(&i).copied()).zip(p.text(e, "to").and_then(|i| p.index.get(&i).copied())).map(|(i, j)| i.min(j));
                if let Some((a, b)) = ends {
                    // a relationship runs between the edges of the two things, not through them
                    let edge = |id: Option<String>, inside: (f64, f64), toward: (f64, f64)| -> (f64, f64) {
                        let Some(r) = id.and_then(|i| p.index.get(&i).copied()).and_then(|i| p.bounds(i)) else { return inside };
                        let (dx, dy) = (toward.0 - inside.0, toward.1 - inside.1);
                        let mut t = 1.0f64;
                        if dx.abs() > 1e-9 {
                            t = t.min(((if dx > 0.0 { r[2] } else { r[0] }) - inside.0) / dx);
                        }
                        if dy.abs() > 1e-9 {
                            t = t.min(((if dy > 0.0 { r[3] } else { r[1] }) - inside.1) / dy);
                        }
                        (inside.0 + dx * t.clamp(0.0, 1.0), inside.1 + dy * t.clamp(0.0, 1.0))
                    };
                    let (a, b) = (edge(p.text(e, "from"), a, b), edge(p.text(e, "to"), b, a));
                    let c = color("color", "#5f6f69");
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
                    let (ux, uy) = (dx / len, dy / len);
                    // a gentle arc, so parallel relationships do not hide each other
                    let mid = ((a.0 + b.0) / 2.0 - uy * len * 0.08, (a.1 + b.1) / 2.0 + ux * len * 0.08);
                    let mut path = BezPath::new();
                    path.move_to(a);
                    path.quad_to(mid, b);
                    out.push(item(&source, path, None, Some((c, width))));
                    out.push(item(&source, Ellipse::new(b, (2.5 * s.max(1.0), 2.5 * s.max(1.0)), 0.0).to_path(0.1), Some(c), None));
                    if let Some(label) = p.text(e, "label") {
                        let size = 11.0;
                        let face = Face { align: 0.5, ..Face::SANS };
                        out.push(item(&source, Affine::translate((mid.0, mid.1 - size * 1.4)) * fonts.layout_with(&label, size, face), Some(c), None));
                    }
                }
            }
            "portal" => {
                let frame = place * RoundedRect::new(x, y, x + w, y + h, p.num(e, "radius", 8.0)).to_path(0.05);
                let back = if has_fill { color("fill", "#000000") } else { alpha_of(theme(world, "bg", "#0d1311"), o) };
                let edge = if p.field(e, "color").is_some() { color("color", "#ffffff") } else { alpha_of(theme(world, "line", "#2a3833"), o) };
                out.push(item(&source, frame.clone(), Some(back), Some((edge, 1.0 * s))));
                let target = p.text(e, "space").unwrap_or_default();
                if depth > 0 && w > 0.0 && h > 0.0 {
                    if let Some(inner) = miniature(world, &target, time, fonts, depth - 1) {
                        let inner = inner.iter().cloned();
                        // (a miniature is always shown at rest)
                        let k = (w / FRAME.0).min(h / FRAME.1);
                        let fit = place * Affine::translate((x + (w - FRAME.0 * k) / 2.0, y + (h - FRAME.1 * k) / 2.0)) * Affine::scale(k);
                        out.push(Cmd::PushClip(frame));
                        for c in inner {
                            out.push(match c {
                                Cmd::Draw(mut i) => {
                                    i.path = fit * i.path;
                                    i.bounds = fit.transform_rect_bbox(i.bounds);
                                    i.fill = i.fill.map(|f| f.transformed(fit));
                                    if let Some((_, sw)) = &mut i.stroke {
                                        *sw *= k * s;
                                    }
                                    Cmd::Draw(i)
                                }
                                Cmd::Shadow { rect, radius, blur, color } => Cmd::Shadow { rect: fit.transform_rect_bbox(rect), radius: radius * k * s, blur: blur * k * s, color },
                                Cmd::PushClip(c) => Cmd::PushClip(fit * c),
                                Cmd::PopClip => Cmd::PopClip,
                                Cmd::Clip(c) => Cmd::Clip(fit * c),
                                Cmd::Unclip => Cmd::Unclip,
                            });
                        }
                        out.push(Cmd::PopClip);
                    }
                }
            }
            _ => {
                let size = p.num(e, "size", 16.0);
                let text = p.text(e, "text").unwrap_or_default();
                let faulted = matches!(p.field(e, "text"), Some(Value::Fault(_)));
                let face = Face::of(medium_kernel::layout::Font::of(p, e), p.num(e, "weight", 400.0), match p.text(e, "align").as_deref() { Some("center") => 0.5, Some("right") => 1.0, _ => 0.0 });
                let laid = p.layout[e].is_some();
                let wrap = p.wrap[e].unwrap_or(if laid { 0.0 } else { p.num(e, "w", 0.0) });
                let text = if wrap > 0.0 { fonts.shorten(&fonts.wrap_as(&text, size, face, wrap, p.edits[e]), size, face, wrap, match (p.num(e, "lines", 0.0).max(0.0) as usize, p.most[e]) { (0, m) => m, (l, 0) => l, (l, m) => l.min(m) }) } else { text };
                let glyphs = fonts.outline(&text, size, face);
                let c = if faulted { hex("#ff6b6b", o) } else { color("color", "#ffffff") };
                // inside a layout the text has a box; its alignment is within that box
                let x = if laid { x + w * face.align } else { x };
                let mut cmd = item(&source, place * Affine::translate((x, y)) * &*glyphs, Some(c), None);
                // hit-test and cull by the text box as set, not by the ink
                if let Cmd::Draw(i) = &mut cmd {
                    let w = fonts.width_with(&text, size, face);
                    let lines = text.split('\n').count().max(1) as f64;
                    i.bounds = place.transform_rect_bbox(Rect::new(x - w * face.align, y, x + w * (1.0 - face.align), y + size * 1.25 * lines));
                }
                out.push(cmd);
            }
        }
        // inside a scrolling group: what lies wholly outside its window is dropped, what crosses its edge is clipped
        // a scrolling group inside another is seen through both windows, so nothing shows past either edge
        let window = inside.window;
        if let Some((g, own)) = inside.scroller {
            let (top, bottom) = out.iter().fold((false, false), |(t, b), c| match c {
                Cmd::Draw(i) if !i.source.is_empty() => (t || (i.bounds.y0 < own[1] - 1.0 && i.bounds.y1 > own[1] - 40.0), b || (i.bounds.y1 > own[3] + 1.0 && i.bounds.y0 < own[3] + 40.0)),
                _ => (t, b),
            });
            if top || bottom {
                match runs_on.iter_mut().find(|r| r.0 == g) {
                    Some(r) => r.1 = [r.1[0] || top, r.1[1] || bottom],
                    None => runs_on.push((g, [top, bottom])),
                }
            }
        }
        if let Some(window) = window {
            out = out.into_iter().flat_map(|c| {
                let b = match &c {
                    Cmd::Draw(i) => i.bounds,
                    Cmd::Shadow { rect, .. } => *rect,
                    _ => return vec![c],
                };
                if b.x1 < window.x0 || b.x0 > window.x1 || b.y1 < window.y0 || b.y0 > window.y1 {
                    vec![]
                } else if b.x0 >= window.x0 - 0.5 && b.x1 <= window.x1 + 0.5 && b.y0 >= window.y0 - 0.5 && b.y1 <= window.y1 + 0.5 {
                    vec![c]
                } else {
                    let c = match c { Cmd::Draw(mut i) => { i.bounds = i.bounds.intersect(window); Cmd::Draw(i) } other => other };
                    vec![Cmd::Clip(window.to_path(0.1)), c, Cmd::Unclip]
                }
            }).collect();
        }
        match beneath {
            Some(i) if i < e => under.entry(i).or_default().append(&mut out),
            _ => {}
        }
        if inside.floats {
            above.append(&mut out);
        }
        if !out.is_empty() {
            all.push((e, out));
        }
    }
    // a link may lie beneath something that draws nothing itself
    for (i, u) in under {
        let at = all.partition_point(|a| a.0 < i);
        match all.get_mut(at).filter(|a| a.0 == i) {
            Some(a) => a.1.splice(0..0, u).for_each(drop),
            None => all.insert(at, (i, u)),
        }
    }
    // where a scrolling group's content runs on past its edge, the edge is soft: the content fades into the
    // surface behind it over a few pixels instead of being sliced. The surface is the group's own fill, or
    // the nearest one around it; with none known, the edge is left as it is
    let mut soft: Vec<Cmd> = vec![];
    for (g, [top, bottom]) in runs_on {
        let Some(b) = p.bounds(g) else { continue };
        let mut holder = Some(g);
        let mut back = None;
        while let (Some(h), None) = (holder, back) {
            back = p.text(h, "fill").filter(|f| f.starts_with('#') && f.len() == 7).map(|f| hex(&f, 1.0));
            holder = p.parent[h];
        }
        let Some(back) = back else { continue };
        let (depth, steps) = (18.0_f64.min((b[3] - b[1]) / 4.0), 9);
        soft.push(Cmd::Clip(RoundedRect::new(b[0], b[1], b[2], b[3], p.num(g, "radius", 0.0).min((b[2] - b[0]) / 2.0).min((b[3] - b[1]) / 2.0)).to_path(0.1)));
        for k in 0..steps {
            // strongest at the edge, gone at the inner end
            let t = 1.0 - k as f64 / steps as f64;
            let (near, far) = (depth * k as f64 / steps as f64, depth * (k + 1) as f64 / steps as f64);
            let c = alpha_of(back, 0.92 * t * t);
            if top {
                soft.push(item("", Rect::new(b[0], b[1] + near, b[2], b[1] + far).to_path(0.1), Some(c), None));
            }
            if bottom {
                soft.push(item("", Rect::new(b[0], b[3] - far, b[2], b[3] - near).to_path(0.1), Some(c), None));
            }
        }
        soft.push(Cmd::Unclip);
    }
    all.into_iter().flat_map(|a| a.1).chain(soft).chain(above).collect()
}

/// The topmost world entity under a point, as "space/entity". Portals answer for themselves.
pub fn hit(cmds: &[Cmd], at: Point, slop: f64) -> Option<&str> {
    let mut depth = 0;
    let mut found = None;
    for c in cmds {
        match c {
            Cmd::PushClip(_) => depth += 1,
            Cmd::PopClip => depth -= 1,
            Cmd::Draw(i) if depth == 0 && !i.source.is_empty() => {
                if i.bounds.inflate(slop, slop).contains(at) {
                    found = Some(i.source.as_str());
                }
            }
            _ => {}
        }
    }
    found
}

/// An overlay shape (not part of the world), for viewers.
pub fn shape(path: BezPath, fill: Option<Paint>, stroke: Option<(Paint, f64)>) -> Cmd {
    let pad = stroke.as_ref().map_or(0.0, |s| s.1 / 2.0 + 0.5);
    let bounds = path.bounding_box().inflate(pad, pad);
    Cmd::Draw(Item { source: String::new(), path, fill, stroke, dash: 0.0, bounds })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG `w` by `h` whose left half is red and right half blue.
    fn halves(w: u32, h: u32) -> Vec<u8> {
        let mut out = vec![];
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        let data: Vec<u8> = (0..w * h).flat_map(|i| if i % w < w / 2 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
        wr.write_image_data(&data).unwrap();
        drop(wr);
        out
    }

    fn pixel(png_bytes: &[u8], x: u32, y: u32) -> [u8; 4] {
        let p = decode_png(png_bytes).unwrap();
        let i = ((y * p.w + x) * 4) as usize;
        [p.rgba[i], p.rgba[i + 1], p.rgba[i + 2], p.rgba[i + 3]]
    }


    thread_local! {
        /// Draws what is out of sight too, as if nothing were skipped.
        pub(crate) static DRAW_ALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Every application in the repository, scrolled to many places: skipping what is out of sight gives the very
    /// same drawing, and what a group shares with its members is what the projection says of each.
    #[test]
    fn skipping_what_is_out_of_sight_changes_no_drawing() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files: Vec<std::path::PathBuf> = ["worlds/initial.json", "worlds/demonstrations.json", "worlds/company.json"].iter().map(|f| root.join(f)).collect();
        let mut dirs = vec![root.join("evals/results")];
        while let Some(d) = dirs.pop() {
            for p in std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
                if p.is_dir() { dirs.push(p) } else if p.to_string_lossy().ends_with("world.json") { files.push(p) }
            }
        }
        let fonts = Fonts::system();
        let (mut drawings, mut scrolled, mut spared) = (0, 0, 0);
        let mut worlds: Vec<World> = files.iter().filter_map(|f| World::from_json(serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()?).ok()).collect();
        // a long list with wrapped, stacked, outlined, shaded and nested things in it
        let mut long = worlds[0].clone();
        long.spaces = [("origin".to_string(), serde_json::json!({
            "page": {"kind": "group", "layout": "column", "w": ["window", "w"], "h": ["window", "h"], "fill": "#101010"},
            "list": {"kind": "group", "in": "page", "layout": "column", "gap": 7, "scroll": true, "grow": 1, "scale": 0.9},
            "row": {"kind": "group", "in": "list", "layout": "row", "gap": 6, "pad": 5, "each": ["range", 0, 300], "fill": "#202020", "color": "#404040", "width": ["+", 1, ["mod", ["index"], 9]], "shadow": ["*", ["mod", ["index"], 4], 9], "radius": 5},
            "words": {"kind": "text", "in": "row", "w": 150, "size": ["+", 10, ["mod", ["index"], 13]], "text": ["if", ["eq", ["mod", ["index"], 3], 0], "one line", "quite a few words that have to go onto several lines here"]},
            "cut": {"kind": "text", "in": "row", "w": 90, "lines": 2, "size": 12, "text": "words that are cut after the second line of them all"},
            "sign": {"kind": "icon", "in": "row", "name": "send", "size": 22},
            "curve": {"kind": "path", "in": "row", "w": 30, "h": 20, "points": ["list", ["list", 0, -90], ["list", 30, 20]], "color": "#ffffff"},
            "inner": {"kind": "group", "in": "row", "layout": "column", "h": 40, "scroll": true},
            "deep": {"kind": "rect", "in": "inner", "each_": 0, "w": 20, "h": 70, "fill": "#ff0000"}
        }))].into_iter().map(|(k, mut v)| { v["deep"].as_object_mut().unwrap().remove("each_"); (k, v) }).collect();
        long.validate().unwrap();
        worlds.push(long);
        for w in &worlds {
            for (space, nodes) in &w.spaces {
                let Some(nodes) = nodes.as_object() else { continue };
                for window in [[900.0, 540.0], [700.0, 330.0]] {
                    let amb = medium_kernel::Ambient { window, ..Default::default() };
                    let Ok(mut p) = medium_kernel::project_in(nodes, &w.library, 0.0, &fonts, &amb) else { continue };
                    let groups: Vec<usize> = p.scrolling().collect();
                    for step in 0..if groups.is_empty() { 1 } else { 14 } {
                        for &g in &groups {
                            let room = (p.content_height(g) - p.geom(g).3).max(0.0);
                            p.offsets.insert(g, if step == 13 { room } else { (step as f64 * 37.7).min(room) });
                            scrolled += usize::from(room > 0.0);
                        }
                        let mut nest = Nest { seen: vec![], at: vec![0; p.ids.len()] };
                        for e in 0..p.ids.len() {
                            let i = nest.within(&p, p.parent[e], 0).of(p.floats(e));
                            let (s, x, y) = p.placement(e);
                            assert!((i.place.0 - s).abs() < 1e-9 && (i.place.1 - x).abs() < 1e-6 && (i.place.2 - y).abs() < 1e-6, "{space}/{}: {:?}", p.ids[e], i.place);
                            assert_eq!((i.hidden || p.field(e, "show").is_some_and(|v| !v.truthy()), i.floats, i.scroller.map(|s| s.0)), (p.hidden(e), p.popover_of(e).is_some(), p.scroller(e).filter(|&g| p.bounds(g).is_some())), "{space}/{}", p.ids[e]);
                            spared += usize::from(out_of_sight(&p, e, p.kind(e), &i));
                        }
                        let a = commands_for(w, space, &p, 0.0, &fonts, 0, 1.0);
                        DRAW_ALL.with(|d| d.set(true));
                        let b = commands_for(w, space, &p, 0.0, &fonts, 0, 1.0);
                        DRAW_ALL.with(|d| d.set(false));
                        assert_eq!(a.len(), b.len(), "{space} at step {step}");
                        assert!(a.iter().zip(&b).all(|(a, b)| format!("{a:?}") == format!("{b:?}")), "{space} at step {step}");
                        drawings += 1;
                    }
                }
            }
        }
        assert!(drawings > 300 && scrolled > 300 && spared > 3000, "{drawings} drawings, {scrolled} scrolled, {spared} spared");
    }

    #[test]
    fn fits_place_a_picture_in_its_box() {
        let img = |fit| Img { name: String::new(), frame: Rect::new(0.0, 0.0, 100.0, 100.0), fit, alpha: 1.0, back: [0; 4] };
        // a picture twice as wide as tall
        assert_eq!(img(Fit::Cover).placement(200, 100) * Point::new(0.0, 0.0), Point::new(-50.0, 0.0));
        assert_eq!(img(Fit::Contain).placement(200, 100) * Point::new(200.0, 100.0), Point::new(100.0, 75.0));
        assert_eq!(img(Fit::Fill).placement(200, 100) * Point::new(200.0, 100.0), Point::new(100.0, 100.0));
    }

    #[test]
    fn image_entities_draw_granted_pixels_and_a_tile_without_them() {
        let ops = [
            serde_json::json!({"op": "space", "space": "t"}),
            serde_json::json!({"op": "create", "space": "t", "id": "pic", "node": {"kind": "image", "src": "flag", "fit": "fill", "x": 0, "y": 0, "w": 100, "h": 50}}),
            serde_json::json!({"op": "create", "space": "t", "id": "none", "node": {"kind": "image", "src": "absent", "x": 0, "y": 60, "w": 100, "h": 40}}),
        ];
        let (w, _) = medium_kernel::apply_batch(&World::empty(), &ops).unwrap();
        let fonts = Fonts::system();
        let cmds = commands(&w, "t", 0.0, &fonts, 0).unwrap();
        let mut pics = Pictures::new();
        pics.insert("flag".into(), decode_png(&halves(4, 2)).unwrap());
        let out = cpu::png_with(&cmds, Rect::new(0.0, 0.0, 100.0, 100.0), 100, [0, 0, 0, 255], &pics);
        let (left, right) = (pixel(&out, 10, 25), pixel(&out, 90, 25));
        assert!(left[0] > 200 && left[2] < 60, "left half is red: {left:?}");
        assert!(right[2] > 200 && right[0] < 60, "right half is blue: {right:?}");
        // without pixels by that name: the stand-in tile, not black
        assert_ne!(pixel(&out, 50, 80), [0, 0, 0, 255]);
        assert!(decode_png(b"not a png").is_none());
    }

    #[test]
    fn a_popover_declared_in_a_scrolling_group_is_not_clipped_by_it() {
        // a scrolling strip at y 100..160 whose menu opens above it, outside the strip
        let ops = [
            serde_json::json!({"op": "space", "space": "t"}),
            serde_json::json!({"op": "create", "space": "t", "id": "strip", "node": {"kind": "group", "layout": "row", "x": 0, "y": 100, "w": 200, "h": 60, "scroll": true}}),
            serde_json::json!({"op": "create", "space": "t", "id": "plus", "node": {"kind": "text", "in": "strip", "text": "+"}}),
            serde_json::json!({"op": "create", "space": "t", "id": "menu", "node": {"kind": "group", "in": "strip", "over": "plus", "side": "above", "layout": "column", "w": 120, "h": 50, "fill": "#ff0000"}}),
        ];
        let (w, _) = medium_kernel::apply_batch(&World::empty(), &ops).unwrap();
        let fonts = Fonts::system();
        let cmds = commands(&w, "t", 0.0, &fonts, 0).unwrap();
        let out = cpu::png_with(&cmds, Rect::new(0.0, 0.0, 200.0, 200.0), 200, [0, 0, 0, 255], &Pictures::new());
        let at = pixel(&out, 40, 75);
        assert!(at[0] > 200 && at[1] < 60, "the menu's fill shows above the strip: {at:?}");
    }
}

#[cfg(test)]
mod light_tests {
    use super::*;

    #[test]
    fn the_light_theme_turns_theme_colours_and_leaves_the_rest() {
        let mut w = World::from_json(serde_json::json!({"version": 1, "spaces": {"origin": {"theme.bg": {"kind": "state", "value": "#101010"}, "n": {"kind": "state", "value": "#101010"}}}, "library": {
            "ink": {"type": "function", "version": 1, "description": "", "params": [], "body": "#f3f2ee", "tests": []},
            "brand": {"type": "function", "version": 1, "description": "", "params": [], "body": "#80c0ff80", "tests": []},
            "twice": {"type": "function", "version": 1, "description": "", "params": ["x"], "body": ["*", ["var", "x"], 2], "tests": []}
        }})).unwrap();
        let before = w.clone();
        lighten(&mut w);
        assert_eq!(w.library["ink"]["body"], "#1c1b19");
        // a colour of the person's own keeps its hue and transparency, and is dark enough to read on white
        let [r, g, b, a] = hex(w.library["brand"]["body"].as_str().unwrap(), 1.0);
        assert!(b > r && b > g && (r as u32 + g as u32 + b as u32) < 420 && a == 128, "{r} {g} {b} {a}");
        assert_eq!(w.library["twice"], before.library["twice"]);
        // a space's own theme follows; an ordinary value that happens to be a colour does not
        assert_eq!(w.spaces["origin"]["theme.bg"]["value"], "#efefef");
        assert_eq!(w.spaces["origin"]["n"]["value"], "#101010");
    }
}
