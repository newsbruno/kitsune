//! The built-in icon set. Most icons are Lineicons (MIT licence, https://lineicons.com), filled outlines drawn on
//! their own 24 or 25 unit grid; the names Lineicons' free set has no match for keep a selection of Lucide (ISC
//! licence, https://lucide.dev), drawn as round strokes on a 24-unit grid. Each line of icons.txt is a name, a tab,
//! the icon's style, a tab, and its SVG paths separated by |. The style is `f<w>x<h>` for a filled icon on a w by
//! h grid (`h` after it mirrors the icon left to right) or `s24` for a stroked one; a filled path starting with `!`
//! is filled even-odd.
const DATA: &str = include_str!("icons.txt");

fn line(name: &str) -> Option<(&'static str, &'static str)> {
    DATA.lines().find_map(|l| l.split_once('\t').filter(|(n, _)| *n == name).and_then(|(_, r)| r.split_once('\t')))
}

/// The path data of an icon: SVG paths separated by |, on the grid its style names.
pub fn get(name: &str) -> Option<&'static str> {
    line(name).map(|(_, d)| d)
}

/// How an icon is drawn: `f<w>x<h>` (filled on that grid, `h` mirrored) or `s24` (stroked).
pub fn style(name: &str) -> Option<&'static str> {
    line(name).map(|(s, _)| s)
}

pub fn names() -> impl Iterator<Item = &'static str> {
    DATA.lines().filter_map(|l| l.split_once('\t').map(|(n, _)| n))
}

/// A few icon names for a hint: those sharing a word with `near`, else a common handful.
pub fn suggest(near: &str) -> String {
    let words: Vec<&str> = near.split(['-', '_', ' ']).filter(|w| w.len() > 2).collect();
    let close: Vec<&str> = names().filter(|n| words.iter().any(|w| n.contains(w))).take(8).collect();
    if close.is_empty() {
        ["plus", "x", "check", "search", "send", "settings", "trash-2", "pencil", "chevron-down", "user", "bot", "paperclip"].join(", ")
    } else {
        close.join(", ")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_icon_has_path_data() {
        let n = super::names().count();
        assert!(n > 150, "{n} icons");
        for name in super::names() {
            let style = super::style(name).unwrap();
            assert!(style == "s24" || style.starts_with('f'), "{name}: {style}");
            for d in super::get(name).unwrap().split('|') {
                let d = d.trim_start_matches('!');
                assert!(d.starts_with('M') || d.starts_with('m'), "{name}: {d}");
            }
        }
        assert!(super::get("send").is_some() && super::get("nope").is_none());
    }
}
