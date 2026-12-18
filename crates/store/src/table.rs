use serde_json::{Value as J,json};
/// The most rows and columns of a file that are kept in the world.
pub const ROWS: usize = 400;
const COLUMNS: usize = 24;

pub struct Table {
    pub columns: Vec<String>,
    /// Each cell a number (in a numeric column) or text.
    pub rows: Vec<Vec<J>>,
    pub numeric: Vec<bool>,
    /// How a numeric column reads in a table: "money" when its cells carried a currency sign, "number" when
    /// they are whole, "right" otherwise.
    pub style: Vec<&'static str>,
    /// How many rows the file had, before the cut to `ROWS`.
    pub total: usize,
}

/// One line of delimited text as cells; quotes may hold the delimiter and doubled quotes.
pub(crate) fn cells(line: &str, sep: char) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (vec![], String::new(), false);
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                cur.push('"');
                it.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push(std::mem::take(&mut cur).trim().to_string()),
            c => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out
}

/// A cell as a number when it reads as one: "$12,500", "18%", "1 204.5" and plain numbers.
fn number(s: &str) -> Option<f64> {
    let t: String = s.trim().chars().filter(|c| !matches!(c, '$' | '€' | '£' | ',' | '%' | ' ' | '\u{a0}')).collect();
    let t = t.strip_prefix("R$").unwrap_or(&t);
    (!t.is_empty() && t.chars().any(|c| c.is_ascii_digit())).then(|| t.parse::<f64>().ok()).flatten().filter(|n| n.is_finite())
}

pub(crate) fn finish(columns: Vec<String>, raw: Vec<Vec<String>>) -> Option<Table> {
    let n = columns.len().min(COLUMNS);
    if n < 2 || raw.is_empty() {
        return None;
    }
    let columns: Vec<String> = columns.into_iter().take(n).enumerate().map(|(i, c)| if c.trim().is_empty() { format!("Column {}", i + 1) } else { c.trim().chars().take(40).collect() }).collect();
    let total = raw.len();
    let raw: Vec<Vec<String>> = raw.into_iter().take(ROWS).map(|mut r| {
        r.resize(n, String::new());
        r
    }).collect();
    // a timestamp reads as a date and a time to the minute
    let stamp = |c: &str| c.len() >= 16 && c.as_bytes()[4] == b'-' && c.as_bytes()[7] == b'-' && matches!(c.as_bytes()[10], b'T' | b' ') && c.as_bytes()[13] == b':' && c[..4].chars().all(|d| d.is_ascii_digit());
    let raw: Vec<Vec<String>> = raw.into_iter().map(|r| r.into_iter().map(|c| if c.is_ascii() && stamp(&c) { format!("{} {}", &c[..10], &c[11..16]) } else { c }).collect()).collect();
    let numeric: Vec<bool> = (0..n).map(|i| !raw.iter().any(|r| r[i].starts_with('0') && r[i].len()>1 && r[i].bytes().all(|b|b.is_ascii_digit())) && raw.iter().any(|r| !r[i].is_empty()) && raw.iter().all(|r| r[i].is_empty() || number(&r[i]).is_some())).collect();
    let rows = raw.iter().map(|r| r.iter().enumerate().map(|(i, c)| if numeric[i] { json!(number(c).unwrap_or(0.0)) } else { json!(c.chars().take(200).collect::<String>()) }).collect()).collect();
    let style = (0..n).map(|i| {
        if !numeric[i] {
            "left"
        } else if raw.iter().any(|r| r[i].contains(['$', '€', '£'])) {
            "money"
        } else if raw.iter().all(|r| number(&r[i]).is_none_or(|v| v.fract() == 0.0)) && quantity(&columns[i]) {
            "number"
        } else {
            "right"
        }
    }).collect();
    Some(Table { columns, rows, numeric, style, total })
}

fn delimited(text: &str) -> Option<Table> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let head = lines.next()?.trim_start_matches('\u{feff}');
    let sep = ['\t', ';', ','].into_iter().max_by_key(|s| cells(head, *s).len()).filter(|s| cells(head, *s).len() >= 2)?;
    let mut reader=csv::ReaderBuilder::new().delimiter(sep as u8).trim(csv::Trim::All).from_reader(text.as_bytes());
    let headers=reader.headers().ok()?.iter().map(String::from).collect();
    let mut raw=Vec::new();
    for row in reader.records(){
        raw.push(row.ok()?.iter().map(String::from).collect());
    }
    finish(headers,raw)
}

/// The first table in Markdown, which is what Docling gives for spreadsheets, PDFs and Office files.
fn markdown(text: &str) -> Option<Table> {
    let row = |l: &str| -> Vec<String> { l.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect() };
    let rule = |l: &str| l.contains('-') && l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
    let lines: Vec<&str> = text.lines().collect();
    let at = (1..lines.len()).find(|&i| rule(lines[i]) && lines[i - 1].trim_start().starts_with('|'))?;
    let body: Vec<Vec<String>> = lines[at + 1..].iter().take_while(|l| l.trim_start().starts_with('|')).filter(|l| !rule(l)).map(|l| row(l)).collect();
    finish(row(lines[at - 1]), body)
}

/// A list of records in JSON, at the top or one level down ({"items": [...]}).
fn records(text: &str) -> Option<Table> {
    let v: J = serde_json::from_str(text).ok()?;
    let list = v.as_array().or_else(|| v.as_object()?.values().find_map(|x| x.as_array().filter(|a| a.first().is_some_and(J::is_object))))?;
    let keys: Vec<String> = list.first()?.as_object()?.iter().filter(|(_, x)| !x.is_object() && !x.is_array()).map(|(k, _)| k.clone()).collect();
    let cell = |x: &J| match x {
        J::String(s) => s.clone(),
        J::Null => String::new(),
        other => other.to_string(),
    };
    finish(keys.clone(), list.iter().filter_map(J::as_object).map(|o| keys.iter().map(|k| o.get(k).map_or(String::new(), cell)).collect()).collect())
}

/// The table a file holds, if it holds one.
pub fn parse(name: &str, text: &str) -> Option<Table> {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "json" => records(text),
        "csv" | "tsv" | "tab" => delimited(text),
        _ => markdown(text).or_else(|| if ext == "txt" { delimited(text) } else { None }),
    }
}

/// Whether a numeric column is a quantity worth adding up, not a year, a code or an identifier.
pub fn quantity(name: &str) -> bool {
    let n = name.to_lowercase();
    !["lat", "lon", "lng", "latitude", "longitude", "id", "year", "ano", "zip", "cep", "code", "codigo", "código", "phone", "number", "no", "#", "date", "month", "day"].iter().any(|k| n == *k || n.ends_with(&format!(" {k}")) || n.ends_with(&format!("_{k}")))
}

