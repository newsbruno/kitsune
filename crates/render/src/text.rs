//! Text as vector outlines, laid out with each glyph's own advance width.
//! Sans and serif are Meridian's own faces, built in; mono, symbols and any script they lack are read from the
//! host system. There is no shaping or kerning yet.
use kurbo::BezPath;
use skrifa::{FontRef, MetadataProvider, instance::{Location, LocationRef, Size}, outline::{DrawSettings, OutlinePen}};

const SANS: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "C:\\Windows\\Fonts\\segoeui.ttf",
];
const MONO: &[&str] = &[
    "/System/Library/Fonts/SFNSMono.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "/System/Library/Fonts/Monaco.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "C:\\Windows\\Fonts\\consola.ttf",
];
const SERIF: &[&str] = &[
    "/System/Library/Fonts/NewYork.ttf",
    "/System/Library/Fonts/Supplemental/Georgia.ttf",
    "/System/Library/Fonts/Supplemental/Charter.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
    "/usr/share/fonts/TTF/DejaVuSerif.ttf",
    "C:\\Windows\\Fonts\\georgia.ttf",
];
const SYMBOLS: &[&str] = &["/System/Library/Fonts/Apple Symbols.ttf", "/System/Library/Fonts/Supplemental/Arial Unicode.ttf", "C:\\Windows\\Fonts\\seguisym.ttf"];

/// How a run of text is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub mono: bool,
    /// A serif face, for headings and figures with character. Sans where the system has none.
    pub serif: bool,
    /// Extra pixels between letters.
    pub spacing: f32,
    /// 100 to 900. Honoured by variable fonts; ignored by fixed ones.
    pub weight: f32,
    /// 0 puts the left edge at the origin, 0.5 the centre, 1 the right edge. Applied per line.
    pub align: f64,
}
impl Face {
    pub fn of(font: medium_kernel::layout::Font, weight: f64, align: f64) -> Face {
        Face { mono: font.mono, serif: font.serif, spacing: font.spacing as f32, weight: weight as f32, align }
    }
    pub const SANS: Face = Face { mono: false, serif: false, spacing: 0.0, weight: 450.0, align: 0.0 };
    pub const MONO: Face = Face { mono: true, serif: false, spacing: 0.0, weight: 400.0, align: 0.0 };
}

/// Real measurement for the kernel's layout pass.
impl medium_kernel::layout::Measure for Fonts {
    fn text(&self, text: &str, size: f64, font: medium_kernel::layout::Font, weight: f64, wrap: Option<f64>, breaking: bool) -> (f64, f64) {
        let face = Face::of(font, weight, 0.0);
        let set = match wrap {
            Some(w) => self.wrap_as(text, size, face, w, breaking),
            None => text.to_string(),
        };
        (self.width_with(&set, size, face), set.split('\n').count().max(1) as f64 * size * 1.25)
    }
    fn name(&self) -> Option<u64> {
        Some(self.id)
    }
}

pub struct Fonts {
    /// Tells these faces from any others loaded in this process: what they measure is remembered by it.
    id: u64,
    sans: Vec<Vec<u8>>,
    mono: Vec<Vec<u8>>,
    serif: Vec<Vec<u8>>,
    symbols: Vec<Vec<u8>>,
    /// Widths already measured, by (text, size, mono, weight). Layout asks for the same strings on every
    /// projection, and a variable font works each glyph's advance out afresh, so measuring dominated layout.
    /// How far each plain character moves the pen, by cut: most text is measured by adding these up.
    advances: std::sync::Mutex<std::collections::HashMap<Cut, std::sync::Arc<[f64; 128]>>>,
    /// Outlines already drawn, by text, cut and alignment: the text on screen is mostly the same in every frame.
    outlines: std::sync::Mutex<std::collections::HashMap<(String, Cut, u64), std::sync::Arc<BezPath>>>,
    widths: std::sync::Mutex<std::collections::HashMap<(String, u64, (bool, bool, u32), u32), f64>>,
}

/// How a face at a size is told from others: size, then style, spacing and weight.
type Cut = (u64, (bool, bool, u32), u32);
fn cut(size: f64, face: Face) -> Cut {
    (size.to_bits(), (face.mono, face.serif, face.spacing.to_bits()), face.weight.to_bits())
}
/// How many outlines are kept before they are drawn afresh.
const OUTLINES_KEPT: usize = 2_000;

/// How many measured strings are kept before the cache starts again.
const WIDTHS_KEPT: usize = 20_000;

struct Pen<'a>(&'a mut BezPath, f64, f64);
impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) { self.0.move_to((self.1 + x as f64, self.2 - y as f64)); }
    fn line_to(&mut self, x: f32, y: f32) { self.0.line_to((self.1 + x as f64, self.2 - y as f64)); }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) { self.0.quad_to((self.1 + a as f64, self.2 - b as f64), (self.1 + x as f64, self.2 - y as f64)); }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.curve_to((self.1 + a as f64, self.2 - b as f64), (self.1 + c as f64, self.2 - d as f64), (self.1 + x as f64, self.2 - y as f64));
    }
    fn close(&mut self) { self.0.close_path(); }
}

/// Instrument Sans and Newsreader, variable in weight (and Newsreader in optical size). See fonts/README.md.
const BUILT_IN_SANS: &[u8] = include_bytes!("../fonts/InstrumentSans.ttf");
const BUILT_IN_SERIF: &[u8] = include_bytes!("../fonts/Newsreader.ttf");

fn load(paths: &[&str]) -> Vec<Vec<u8>> {
    paths.iter().filter_map(|p| std::fs::read(p).ok()).collect()
}

impl Fonts {
    pub fn system() -> Fonts {
        let mut sans: Vec<Vec<u8>> = std::env::var("MEDIUM_FONT").ok().into_iter().filter_map(|p| std::fs::read(p).ok()).collect();
        // the built-in faces first; the system's after them, for the characters these do not have
        sans.push(BUILT_IN_SANS.to_vec());
        sans.extend(load(SANS));
        let mut serif = vec![BUILT_IN_SERIF.to_vec()];
        serif.extend(load(SERIF));
        static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Fonts { id: MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed), sans, mono: load(MONO), serif, symbols: load(SYMBOLS), widths: Default::default(), advances: Default::default(), outlines: Default::default() }
    }
    pub fn is_empty(&self) -> bool {
        self.sans.is_empty() && self.mono.is_empty()
    }

    /// Large sans headings are set slightly tight.
    fn tracking(size: f64, face: Face) -> f64 {
        if !face.mono && size >= 22.0 { -0.018 * size + face.spacing as f64 } else { face.spacing as f64 }
    }
    /// The width of plain text from its characters' advances, exactly as `walk` finds it. None for other text.
    fn plain_width(&self, text: &str, size: f64, face: Face) -> Option<f64> {
        if !text.is_ascii() {
            return None;
        }
        let key = cut(size, face);
        let known = self.advances.lock().ok()?.get(&key).cloned();
        let by = match known {
            Some(a) => a,
            None => {
                // each character before a 0, one to a line: where the 0 stands is how far the character went
                let chars: Vec<u8> = (0..128).filter(|c| *c != b'\n').collect();
                let lines: Vec<String> = chars.iter().map(|c| format!("{}0", *c as char)).collect();
                let mut by = [0.0; 128];
                let (mut line, mut last) = (0, f64::NAN);
                self.walk(&lines.join("\n"), size, Face { align: 0.0, ..face }, |_, _, _, x, y| {
                    if y != last {
                        line = if last.is_nan() { 0 } else { line + 1 };
                        last = y;
                    }
                    by[chars[line] as usize] = x;
                });
                // without the line for 0 in every place the count above would slip
                if line + 1 != chars.len() {
                    return None;
                }
                let by = std::sync::Arc::new(by);
                let mut all = self.advances.lock().ok()?;
                if all.len() >= 400 {
                    all.clear();
                }
                all.insert(key, by.clone());
                by
            }
        };
        let tracking = Fonts::tracking(size, face);
        Some(text.split('\n').map(|l| l.bytes().map(|b| by[b as usize]).sum::<f64>() - if l.is_empty() { 0.0 } else { tracking }).fold(0.0, f64::max))
    }
    /// As `layout_with`, kept for the next time the same text is drawn.
    pub fn outline(&self, text: &str, size: f64, face: Face) -> std::sync::Arc<BezPath> {
        let key = (text.to_string(), cut(size, face), (face.align as f64).to_bits());
        if let Some(p) = self.outlines.lock().ok().and_then(|m| m.get(&key).cloned()) {
            return p;
        }
        let path = std::sync::Arc::new(self.layout_with(text, size, face));
        if let Ok(mut m) = self.outlines.lock() {
            if m.len() >= OUTLINES_KEPT {
                m.clear();
            }
            m.insert(key, path.clone());
        }
        path
    }

    fn walk(&self, text: &str, size: f64, face: Face, mut each: impl FnMut(&FontRef, &Location, skrifa::GlyphId, f64, f64)) -> f64 {
        let none = Vec::new();
        let (first, second) = if face.mono { (&self.mono, &self.sans) } else { (&self.sans, &self.mono) };
        let lead = if face.serif && !face.mono { &self.serif } else { &none };
        let stack: Vec<(FontRef, Location)> = lead.iter().chain(first.iter()).chain(second.iter()).chain(self.symbols.iter()).filter_map(|d| FontRef::from_index(d, 0).ok()).map(|f| {
            // a serif with an optical-size axis is drawn in the cut made for this size: sturdier when small
            let loc = if face.serif { f.axes().location([("wght", face.weight.clamp(100.0, 900.0)), ("opsz", size as f32)]) } else { f.axes().location([("wght", face.weight.clamp(100.0, 900.0))]) };
            (f, loc)
        }).collect();
        let px = Size::new(size as f32);
        // large sans headings are set slightly tight; a mono run keeps one cell width so columns line up
        let tracking = Fonts::tracking(size, face);
        let cell = if face.mono { stack.first().and_then(|(f, l)| f.charmap().map('0').and_then(|z| f.glyph_metrics(px, l).advance_width(z))).map(|a| a as f64) } else { None };
        let place = |ch: char| stack.iter().find_map(|(f, l)| f.charmap().map(ch).filter(|g| g.to_u32() != 0).map(|g| (f, l, g)));
        let advance = |f: &FontRef, l: &Location, g| cell.map_or_else(|| f.glyph_metrics(px, l).advance_width(g).map_or(size * 0.55, |a| a as f64) + tracking, |c| c + face.spacing as f64);
        let (mut widest, mut y) = (0.0f64, size * 0.94);
        for line in text.split('\n') {
            let line_width: f64 = line.chars().map(|ch| place(ch).map_or(size * 0.55, |(f, l, g)| advance(f, l, g))).sum::<f64>() - if line.is_empty() { 0.0 } else { tracking };
            let mut x = -line_width * face.align;
            for ch in line.chars() {
                match place(ch) {
                    Some((f, l, g)) => {
                        each(f, l, g, x, y);
                        x += advance(f, l, g);
                    }
                    None => x += size * 0.55,
                }
            }
            widest = widest.max(line_width);
            y += size * 1.25;
        }
        widest
    }

    /// Outlines for `text`, its first line's top at y = 0 and its anchor (per `face.align`) at x = 0.
    pub fn layout_with(&self, text: &str, size: f64, face: Face) -> BezPath {
        let mut path = BezPath::new();
        self.walk(text, size, face, |f, l, g, x, y| {
            if let Some(o) = f.outline_glyphs().get(g) {
                let _ = o.draw(DrawSettings::unhinted(Size::new(size as f32), LocationRef::from(l)), &mut Pen(&mut path, x, y));
            }
        });
        path
    }
    /// Breaks `text` into lines no wider than `width`, at spaces. A single word longer than the width is
    /// broken where the line ends, so nothing is ever wider than `width` (but for one glyph that is).
    pub fn wrap(&self, text: &str, size: f64, face: Face, width: f64) -> String {
        self.wrap_as(text, size, face, width, true)
    }
    /// As `wrap`; without `breaking`, a word in a box too narrow for eight of its letters stays on one line
    /// and ends in an ellipsis: text that is only read is never stacked letter by letter.
    pub fn wrap_as(&self, text: &str, size: f64, face: Face, width: f64, breaking: bool) -> String {
        let space = self.width_with(" ", size, face);
        let mut out = String::new();
        for (n, para) in text.split('\n').enumerate() {
            if n > 0 {
                out.push('\n');
            }
            let mut used = 0.0;
            for word in para.split(' ') {
                let w = self.width_with(word, size, face);
                if used > 0.0 && used + space + w > width {
                    out.push('\n');
                    used = 0.0;
                } else if used > 0.0 {
                    out.push(' ');
                    used += space;
                }
                if w <= width {
                    out.push_str(word);
                    used += w;
                    continue;
                }
                // a line with room for a fair piece of the word (an address, a link) still breaks it; a sliver
                // that would stack it two or three letters at a time shows its start and an ellipsis instead
                let sliver = width < self.width_with(&word.chars().take(8).collect::<String>(), size, face);
                if !breaking && sliver {
                    let mut cut = word.to_string();
                    while cut.chars().count() > 1 && self.width_with(&format!("{cut}…"), size, face) > width {
                        cut.pop();
                    }
                    out.push_str(&cut);
                    out.push('…');
                    used = width;
                    continue;
                }
                let mut buf = [0u8; 4];
                for ch in word.chars() {
                    let c = self.width_with(ch.encode_utf8(&mut buf), size, face);
                    if used > 0.0 && used + c > width {
                        out.push('\n');
                        used = 0.0;
                    }
                    out.push(ch);
                    used += c;
                }
            }
        }
        out
    }
    /// Lines already broken, kept to the first `lines`: when some are left out, the last one kept ends in an
    /// ellipsis and still fits `width`.
    pub fn shorten(&self, set: &str, size: f64, face: Face, width: f64, lines: usize) -> String {
        if lines == 0 || set.split('\n').count() <= lines {
            return set.to_string();
        }
        let mut kept: Vec<&str> = set.split('\n').take(lines).collect();
        let mut last = kept.pop().unwrap_or("").trim_end().to_string();
        while !last.is_empty() && self.width_with(&format!("{last}…"), size, face) > width {
            last.pop();
            last.truncate(last.trim_end().len());
        }
        let mut out = kept.join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        out + &last + "…"
    }
    /// Width of the widest line.
    pub fn width_with(&self, text: &str, size: f64, face: Face) -> f64 {
        if let Some(w) = self.plain_width(text, size, face) {
            return w;
        }
        let key = (text.to_string(), size.to_bits(), (face.mono, face.serif, face.spacing.to_bits()), face.weight.to_bits());
        if let Some(w) = self.widths.lock().ok().and_then(|m| m.get(&key).copied()) {
            return w;
        }
        // alignment moves glyphs, not the width
        let w = self.walk(text, size, face, |_, _, _, _, _| {});
        if let Ok(mut m) = self.widths.lock() {
            if m.len() >= WIDTHS_KEPT {
                m.clear();
            }
            m.insert(key, w);
        }
        w
    }
    pub fn layout(&self, text: &str, size: f64) -> BezPath {
        self.layout_with(text, size, Face::SANS)
    }
    pub fn width(&self, text: &str, size: f64) -> f64 {
        self.width_with(text, size, Face::SANS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_measures_the_same_by_its_characters_as_when_set() {
        let fonts = Fonts::system();
        if fonts.is_empty() {
            return;
        }
        for (size, face) in [(12.0, Face::SANS), (31.0, Face { weight: 650.0, ..Face::SANS }), (13.5, Face { mono: true, ..Face::SANS }), (24.0, Face { serif: true, spacing: 1.5, ..Face::SANS }), (11.0, Face { spacing: -0.5, align: 0.5, ..Face::SANS })] {
            for text in ["", " ", "Open pipeline", "a\nlonger second line\n", "AV To. 1,024 (50%)", "tab\there\u{7f}"] {
                let set = fonts.walk(text, size, face, |_, _, _, _, _| {});
                assert_eq!(fonts.plain_width(text, size, face), Some(set), "{text:?} at {size}");
            }
        }
        assert_eq!(fonts.plain_width("café", 12.0, Face::SANS), None);
        assert_eq!(*fonts.outline("Open", 12.0, Face::SANS), fonts.layout_with("Open", 12.0, Face::SANS));
    }

    #[test]
    fn a_long_word_is_broken_to_the_width_and_lines_end_in_an_ellipsis() {
        let fonts = Fonts::system();
        if fonts.is_empty() {
            return;
        }
        let set = fonts.wrap("maria.fernanda.albuquerque@acme-industries.example.com", 13.0, Face::SANS, 80.0);
        assert!(set.lines().count() > 2 && set.lines().all(|l| fonts.width_with(l, 13.0, Face::SANS) <= 80.0), "{set}");
        assert_eq!(set.replace('\n', ""), "maria.fernanda.albuquerque@acme-industries.example.com");
        let one = fonts.shorten(&set, 13.0, Face::SANS, 80.0, 1);
        assert!(one.ends_with('…') && !one.contains('\n') && fonts.width_with(&one, 13.0, Face::SANS) <= 80.0, "{one}");
        // text that already fits is left as it is
        assert_eq!(fonts.shorten("Open", 13.0, Face::SANS, 80.0, 1), "Open");
    }
}
