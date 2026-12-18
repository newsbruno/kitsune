//! Quick edits. A person points at one part and types a few words: "wider", "um pouco mais pra esquerda",
//! "make it red". A small model, trained in this process from sentences the engine writes itself and from
//! the edits the person confirmed before, reads the sentence into one typed decision: which of a fixed set
//! of edits, how much, which colour. The exact values (a number, a quoted text, a hex colour) are read from
//! the sentence as written. The kernel then applies the operations on a copy and checks that they did what
//! the decision says. Anything the model is not sure of is left to an agent.
//!
//! The model is a linear reader over hashed words and letter groups: about 1.3 million weights, trained in well
//! under a second, answering in microseconds. It proposes; it never changes the world.
mod edit;
pub mod teach;

pub use edit::{Pass, Quick, propose};
use std::sync::OnceLock;

pub const KINDS: [&str; 28] = [
    "move_left", "move_right", "move_up", "move_down", "wider", "narrower", "taller", "shorter", "bigger", "smaller", "colour", "text", "bolder", "lighter", "rounder", "sharper", "fainter", "solider", "pad_more",
    "pad_less", "gap_more", "gap_less", "align_left", "align_center", "align_right", "hide", "delete", "other",
];
pub const OTHER: usize = 27;
pub const AMOUNTS: [&str; 3] = ["none", "little", "lot"];
pub const COLOURS: [&str; 9] = ["none", "coral", "good", "blue", "accent", "warn", "ink3", "white", "black"];
const HEADS: [(usize, usize); 3] = [(0, 28), (28, 3), (31, 9)];
const OUT: usize = 40;
const D: usize = 1 << 15;
/// Below this the model's reading is not acted on. On sentences it had never seen, written by another
/// model, it was right 96 to 99 times in 100 above this line, and acted on a little over half of them.
pub const SURE: f32 = 0.7;

/// One labelled sentence: the edit, the amount and the colour, as indexes into the lists above.
pub type Example = (String, [u8; 3]);

pub fn kind_index(name: &str) -> Option<usize> {
    KINDS.iter().position(|k| *k == name)
}

/// Lower case, without accents, so "à esquerda" and "a esquerda" read the same.
pub fn plain(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '“' | '”' | '«' | '»' => '"',
            '’' | '‘' => '\'',
            c => c,
        })
        .collect()
}

/// The words of a sentence as the model sees them: quoted text is one mark, a number another, so the
/// model learns that something is named or counted and not which.
fn tokens(sentence: &str) -> Vec<String> {
    let s = plain(sentence);
    let mut out: Vec<String> = vec![];
    let mut word = String::new();
    let mut chars = s.chars().peekable();
    let flush = |word: &mut String, out: &mut Vec<String>| {
        if !word.is_empty() {
            let w = std::mem::take(word);
            out.push(if w.chars().next().is_some_and(|c| c.is_ascii_digit()) { if w.ends_with("px") || w.chars().all(|c| c.is_ascii_digit() || c == '.') { "0n".into() } else { w } } else { w });
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                flush(&mut word, &mut out);
                let mut closed = false;
                for q in chars.by_ref() {
                    if q == '"' {
                        closed = true;
                        break;
                    }
                }
                let _ = closed;
                out.push("0q".into());
            }
            '#' if chars.peek().is_some_and(char::is_ascii_hexdigit) => {
                flush(&mut word, &mut out);
                while chars.peek().is_some_and(char::is_ascii_hexdigit) {
                    chars.next();
                }
                out.push("0h".into());
            }
            '%' => {
                flush(&mut word, &mut out);
                out.push("0p".into());
            }
            '.' | ',' if word.chars().last().is_some_and(|l| l.is_ascii_digit()) && chars.peek().is_some_and(char::is_ascii_digit) => word.push('.'),
            c if c.is_alphanumeric() => word.push(c),
            '\'' => {}
            _ => flush(&mut word, &mut out),
        }
    }
    flush(&mut word, &mut out);
    out
}

fn bucket(tag: u8, text: &str) -> u32 {
    let mut h: u64 = 0xcbf29ce484222325 ^ tag as u64;
    for b in text.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    ((h ^ (h >> 29)) % D as u64) as u32
}

/// What the model reads: each word, each pair of words that stand close, and the groups of two to four letters
/// inside each word (which is what lets "widr" and "largura" land near "wider" and "largo").
pub fn features(sentence: &str) -> Vec<u32> {
    let toks = tokens(sentence);
    let mut f = vec![];
    for (i, t) in toks.iter().enumerate() {
        f.push(bucket(1, t));
        if i + 1 < toks.len() {
            f.push(bucket(2, &format!("{t} {}", toks[i + 1])));
        }
        // two words near each other, in either order: "reduce ... radius", "less ... transparent"
        for u in toks.iter().skip(i + 2).take(3) {
            f.push(bucket(4, &if t < u { format!("{t} {u}") } else { format!("{u} {t}") }));
        }
        if !t.starts_with('0') {
            let padded: Vec<char> = std::iter::once('^').chain(t.chars()).chain(std::iter::once('$')).collect();
            for n in 2..=4 {
                for w in padded.windows(n) {
                    f.push(bucket(3, &w.iter().collect::<String>()));
                }
            }
        }
    }
    // the shape of the sentence: how long it is, how it starts and how it ends. "make it red" and
    // "make it red on hover" differ only there, and one is an edit while the other is behaviour.
    f.push(bucket(5, match toks.len() { 0..=4 => ["0", "1", "2", "3", "4"][toks.len()], 5..=6 => "5", 7..=9 => "7", _ => "10" }));
    if let (Some(first), Some(last)) = (toks.first(), toks.last()) {
        f.push(bucket(6, first));
        f.push(bucket(7, last));
    }
    f.sort_unstable();
    f.dedup();
    f
}

pub struct Model {
    w: Vec<f32>,
    b: [f32; OUT],
}

/// What the model reads in one sentence.
#[derive(Clone, Debug)]
pub struct Reading {
    pub kind: usize,
    /// How sure it is of the edit, 0 to 1.
    pub sure: f32,
    pub amount: usize,
    pub colour: usize,
}

impl Model {
    fn scores(&self, f: &[u32]) -> [f32; OUT] {
        let mut z = self.b;
        let x = 1.0 / (f.len().max(1) as f32).sqrt();
        for &i in f {
            let row = &self.w[i as usize * OUT..(i as usize + 1) * OUT];
            for (zo, w) in z.iter_mut().zip(row) {
                *zo += w * x;
            }
        }
        for (from, n) in HEADS {
            let top = z[from..from + n].iter().cloned().fold(f32::MIN, f32::max);
            let sum: f32 = z[from..from + n].iter().map(|v| (v - top).exp()).sum();
            z[from..from + n].iter_mut().for_each(|v| *v = (*v - top).exp() / sum);
        }
        z
    }

    pub fn read(&self, sentence: &str) -> Reading {
        let z = self.scores(&features(sentence));
        let best = |(from, n): (usize, usize)| (0..n).max_by(|a, b| z[from + a].total_cmp(&z[from + b])).unwrap_or(0);
        let kind = best(HEADS[0]);
        Reading { kind, sure: z[kind], amount: best(HEADS[1]), colour: best(HEADS[2]) }
    }

    /// Trains on the given sentences: a softmax for each of the three decisions over the same features.
    pub fn train(examples: &[Example], epochs: usize, seed: u64) -> Model {
        let mut m = Model { w: vec![0.0; D * OUT], b: [0.0; OUT] };
        let data: Vec<(Vec<u32>, [u8; 3])> = examples.iter().map(|(s, l)| (features(s), *l)).collect();
        let mut order: Vec<usize> = (0..data.len()).collect();
        let mut rng = teach::Rng::new(seed);
        for epoch in 0..epochs {
            for i in (1..order.len()).rev() {
                order.swap(i, rng.below(i + 1));
            }
            let rate = 0.6 / (1.0 + epoch as f32 * 0.5);
            for &at in &order {
                let (f, label) = &data[at];
                let mut g = m.scores(f);
                for (h, (from, _)) in HEADS.iter().enumerate() {
                    g[from + label[h] as usize] -= 1.0;
                }
                let x = 1.0 / (f.len().max(1) as f32).sqrt();
                for &i in f {
                    let row = &mut m.w[i as usize * OUT..(i as usize + 1) * OUT];
                    for (w, go) in row.iter_mut().zip(&g) {
                        *w -= rate * go * x;
                    }
                }
                for (b, go) in m.b.iter_mut().zip(&g) {
                    *b -= rate * 0.1 * go;
                }
            }
        }
        m
    }
}

static MODEL: OnceLock<Model> = OnceLock::new();

/// The engine's own teaching set plus what this person confirmed, each of theirs counted several times.
pub fn training_set(own: &[Example]) -> Vec<Example> {
    let mut set = teach::sentences(40_000, 7);
    for e in own.iter().rev().take(2000) {
        for _ in 0..6 {
            set.push(e.clone());
        }
    }
    set
}

/// The model for this process, trained on first use. `own` is read only by the call that trains.
pub fn model_with(own: &[Example]) -> &'static Model {
    MODEL.get_or_init(|| Model::train(&training_set(own), 6, 11))
}

pub fn model() -> &'static Model {
    model_with(&[])
}

/// The person's confirmed edits as examples: one a line, `kind<TAB>amount<TAB>colour<TAB>sentence`.
pub fn parse_examples(text: &str) -> Vec<Example> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.splitn(4, '\t');
            let (k, a, c, s) = (p.next()?, p.next()?, p.next()?, p.next()?);
            let label = [kind_index(k.trim())? as u8, AMOUNTS.iter().position(|x| *x == a.trim())? as u8, COLOURS.iter().position(|x| *x == c.trim())? as u8];
            (!s.trim().is_empty()).then(|| (s.trim().to_string(), label))
        })
        .collect()
}

pub fn example_line(kind: &str, r: &Reading, sentence: &str) -> String {
    format!("{kind}\t{}\t{}\t{}\n", AMOUNTS[r.amount], COLOURS[r.colour], sentence.replace(['\t', '\n'], " "))
}

/// The exact values a sentence carries, read as written and not guessed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slots {
    /// A number, whether it is a percentage, and whether the sentence sets it ("to 200") or changes by it.
    pub number: Option<(f64, bool, bool)>,
    /// A factor said in a word: twice, half.
    pub factor: Option<f64>,
    pub hex: Option<String>,
    pub quoted: Option<String>,
    /// What follows "to", "say" and the like, when nothing is quoted.
    pub tail: Option<String>,
}

pub fn slots(sentence: &str) -> Slots {
    let mut s = Slots::default();
    let original: Vec<char> = sentence.chars().collect();
    let low: Vec<char> = plain(sentence).chars().collect();
    // quoted text, with the capitals it was typed with
    if let Some(a) = low.iter().position(|c| *c == '"') {
        if let Some(len) = low[a + 1..].iter().position(|c| *c == '"') {
            if low.len() == original.len() {
                s.quoted = Some(original[a + 1..a + 1 + len].iter().collect());
            }
        }
    }
    let outside: String = {
        let mut inside = false;
        low.iter().map(|c| { if *c == '"' { inside = !inside; ' ' } else if inside { ' ' } else { *c } }).collect()
    };
    if let Some(at) = outside.find('#') {
        let hex: String = outside[at + 1..].chars().take_while(char::is_ascii_hexdigit).collect();
        if matches!(hex.len(), 3 | 6 | 8) {
            s.hex = Some(format!("#{hex}"));
        }
    }
    let words: Vec<&str> = outside.split(|c: char| c.is_whitespace()).filter(|w| !w.is_empty()).collect();
    for (i, w) in words.iter().enumerate() {
        let w = w.trim_matches(|c: char| !(c.is_alphanumeric() || c == '%' || c == '.' || c == ','));
        let digits: String = w.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect::<String>().replace(',', ".");
        if digits.is_empty() || w.starts_with('#') || s.number.is_some() {
            continue;
        }
        let Ok(v) = digits.trim_end_matches('.').parse::<f64>() else { continue };
        let rest = &w[digits.len()..];
        if rest == "x" || words.get(i + 1).is_some_and(|n| ["x", "times", "vezes"].contains(n)) {
            s.factor = Some(v);
            continue;
        }
        let pct = rest.starts_with('%') || words.get(i + 1).is_some_and(|n| ["%", "percent", "porcento"].contains(n)) || (words.get(i + 1) == Some(&"por") && words.get(i + 2) == Some(&"cento"));
        // "to 200" sets it; so does a bare number with no word of change ("width 200", "opacity 50%")
        let before = i.checked_sub(1).map(|j| words[j]);
        let to = before.is_some_and(|b| ["to", "para", "pra", "="].contains(&b) || b.ends_with(':') || b.ends_with('='));
        let relative = words.iter().any(|x| {
            let x = x.trim_matches(|c: char| !c.is_alphanumeric());
            ["by", "more", "less", "mais", "menos", "increase", "decrease", "reduce", "raise", "lower", "sobe", "baixa", "move", "shift", "nudge", "push", "bump", "add", "cut", "trim", "tira", "corta", "left", "right", "up", "down", "esquerda", "direita", "cima", "baixo", "wider", "narrower", "taller", "shorter", "bigger", "smaller", "larger", "rounder", "sharper", "fainter", "bolder", "lighter", "higher", "thinner", "thicker", "maior", "menor"].contains(&x)
                || ["aument", "diminu", "reduz", "empurr", "desloc", "cresc", "encolh"].iter().any(|stem| x.starts_with(stem))
        });
        let sets = to || !relative;
        s.number = Some((v, pct, sets));
    }
    for (w, f) in [("twice", 2.0), ("double", 2.0), ("dobro", 2.0), ("dobra", 2.0), ("triple", 3.0), ("triplo", 3.0), ("half", 0.5), ("metade", 0.5), ("halve", 0.5)] {
        if s.factor.is_none() && words.iter().any(|x| x.trim_matches(|c: char| !c.is_alphanumeric()) == w) {
            s.factor = Some(f);
        }
    }
    if s.quoted.is_none() && low.len() == original.len() {
        let spaced = format!(" {} ", low.iter().collect::<String>());
        let marks = [" to ", " say ", " says ", " with ", " call it ", " para ", " por ", " diga ", " dizer ", " escreve ", " escreva ", " write ", " de ", ": "];
        if let Some((at, m)) = marks.iter().filter_map(|m| spaced.rfind(m).map(|at| (at + m.len(), m))).max_by_key(|(at, _)| *at) {
            let _ = m;
            // positions are in bytes of the lowered text; count characters to cut the original
            let chars_before = spaced[..at].chars().count().saturating_sub(1);
            let tail: String = original.iter().skip(chars_before).collect::<String>().trim().trim_end_matches(['.', '!']).to_string();
            if !tail.is_empty() {
                s.tail = Some(tail);
            }
        }
    }
    s
}

/// How well a model reads a labelled set: the share of edits read right, and, of those it would act on
/// (sure enough, and not "other"), how many are right.
pub fn score(m: &Model, set: &[Example], sure: f32, lenient: bool) -> serde_json::Value {
    let (mut right, mut acted, mut acted_right, mut amount, mut colour, mut colours, mut simple, mut to_agent, mut others, mut others_kept) = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    let mut by: Vec<[usize; 2]> = vec![[0, 0]; KINDS.len()];
    let mut wrong = vec![];
    for (s, l) in set {
        let r = m.read(s);
        // with a number that sets the value ("width to 120"), widening and narrowing are the same edit
        let pair = |k: usize| if (4..10).contains(&k) || (12..22).contains(&k) { Some(k / 2) } else { None };
        let same = r.kind == l[0] as usize || (slots(s).number.is_some_and(|n| n.2) && pair(r.kind).is_some() && pair(r.kind) == pair(l[0] as usize));
        let ok = if lenient { same } else { r.kind == l[0] as usize };
        right += ok as usize;
        by[l[0] as usize][0] += 1;
        by[l[0] as usize][1] += ok as usize;
        let acts = r.kind != OTHER && r.sure >= sure;
        if acts {
            acted += 1;
            acted_right += ok as usize;
            if !ok && wrong.len() < 40 {
                wrong.push(serde_json::json!({"sentence": s, "is": KINDS[l[0] as usize], "read": KINDS[r.kind], "sure": (r.sure * 100.0).round() / 100.0}));
            }
        }
        if l[0] as usize == OTHER {
            others += 1;
            others_kept += !acts as usize;
        } else {
            simple += 1;
            to_agent += !acts as usize;
            if ok {
                amount += (r.amount == l[1] as usize) as usize;
                if l[0] as usize == 10 {
                    colours += 1;
                    colour += (r.colour == l[2] as usize) as usize;
                }
            }
        }
    }
    let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { (a as f64 * 1000.0 / b as f64).round() / 10.0 };
    serde_json::json!({
        "sentences": set.len(), "edit_read_right": pct(right, set.len()),
        "acted_on": pct(acted, set.len()), "right_when_acted_on": pct(acted_right, acted), "wrong_edits_per_100_sentences": pct(acted - acted_right, set.len()),
        "simple_edits_left_to_the_agent": pct(to_agent, simple), "other_requests_left_to_the_agent": pct(others_kept, others),
        "amount_right_when_edit_right": pct(amount, right - by[OTHER][1]), "colour_right_when_edit_right": pct(colour, colours),
        "by_edit": KINDS.iter().enumerate().filter(|(i, _)| by[*i][0] > 0).map(|(i, k)| (k.to_string(), serde_json::json!(pct(by[i][1], by[i][0])))).collect::<serde_json::Map<_, _>>(),
        "wrong": wrong,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use medium_kernel::{Ambient, World, apply_batch, layout::Estimate};
    use serde_json::json;

    fn world() -> World {
        let ops = [
            json!({"op": "define", "name": "coral", "description": "the theme's red", "params": [], "body": "#ff6b5c"}),
            json!({"op": "space", "space": "s"}),
            json!({"op": "create", "space": "s", "id": "card", "node": {"kind": "group", "x": 40, "y": 40, "w": 300, "h": 160, "layout": "column", "gap": 8, "pad": 12, "radius": 8, "fill": "#222222"}}),
            json!({"op": "create", "space": "s", "id": "title", "node": {"kind": "text", "in": "card", "text": "Numbers", "size": 18}}),
            json!({"op": "create", "space": "s", "id": "btn", "node": {"kind": "group", "in": "card", "layout": "row", "pad": 6, "fill": ["if", ["hover"], "#444444", "#333333"]}}),
            json!({"op": "create", "space": "s", "id": "btn_t", "node": {"kind": "text", "in": "btn", "text": "Open", "size": 13}}),
            json!({"op": "create", "space": "s", "id": "box", "node": {"kind": "rect", "x": 400, "y": 60, "w": 100, "h": 80, "fill": "#335577"}}),
        ];
        apply_batch(&World::empty(), &ops).unwrap().0
    }
    fn ask(w: &World, id: &str, s: &str) -> Result<Quick, Pass> {
        propose(w, "s", id, s, &Estimate, &Ambient::default())
    }

    #[test]
    fn the_model_reads_plain_requests_in_two_languages() {
        let m = model();
        for (s, k) in [("wider", "wider"), ("make it wider", "wider"), ("mais largo", "wider"), ("make it red", "colour"), ("deixa isso azul", "colour"), ("bigger", "bigger"), ("um pouco menor", "smaller"), ("move it to the left", "move_left"), ("mais pra baixo", "move_down"), ("delete it", "delete"), ("esconde", "hide"), ("more padding", "pad_more"), ("negrito", "bolder"), ("rename to \"Save\"", "text"), ("centraliza", "align_center")] {
            let r = m.read(s);
            assert_eq!(KINDS[r.kind], k, "{s}");
            assert!(r.sure >= SURE, "{s}: only {} sure", r.sure);
        }
        // behaviour, questions and conditions are not quick edits
        for s in ["when clicked, add a new task", "make it red on hover", "why is this so small?", "remove the finished tasks from the list", "ao clicar, abrir o painel", "esconde isso só no celular", "make it work"] {
            let r = m.read(s);
            assert!(r.kind == OTHER || r.sure < SURE, "{s} was read as {}", KINDS[r.kind]);
        }
        assert_eq!(AMOUNTS[m.read("a bit wider").amount], "little");
        assert_eq!(AMOUNTS[m.read("muito mais largo").amount], "lot");
        assert_eq!(COLOURS[m.read("make it green").colour], "good");
    }

    #[test]
    fn exact_values_are_read_as_written() {
        assert_eq!(slots("wider by 40").number, Some((40.0, false, false)));
        assert_eq!(slots("set the width to 300 px").number, Some((300.0, false, true)));
        assert_eq!(slots("opacity 50%").number, Some((50.0, true, true)));
        assert_eq!(slots("aumenta a largura em 20").number, Some((20.0, false, false)));
        assert_eq!(slots("half the size").factor, Some(0.5));
        assert_eq!(slots("make it #ff8800").hex.as_deref(), Some("#ff8800"));
        assert_eq!(slots("rename it to \"Save Changes\"").quoted.as_deref(), Some("Save Changes"));
        assert_eq!(slots("say Download now").tail.as_deref(), Some("Download now"));
    }

    #[test]
    fn the_kernel_checks_what_the_model_proposes() {
        let w = world();
        // an edit that does what it says
        let q = ask(&w, "box", "wider").unwrap();
        assert_eq!(q.ops, vec![json!({"op": "patch", "space": "s", "id": "box", "fields": {"w": 125}})]);
        assert_eq!(ask(&w, "box", "set the width to 300").unwrap().ops[0]["fields"]["w"], 300);
        assert_eq!(ask(&w, "box", "move it to the right").unwrap().ops[0]["fields"]["x"], 424);
        // the words of a button are the one text inside it; a colour that answers the pointer keeps doing so
        assert_eq!(ask(&w, "btn", "rename to \"Close\"").unwrap().ops[0], json!({"op": "patch", "space": "s", "id": "btn_t", "fields": {"text": "Close"}}));
        assert_eq!(ask(&w, "btn", "make it red").unwrap().ops[0]["fields"]["fill"], json!(["if", ["hover"], "#444444", ["coral"]]));
        // removing a group takes what is inside it
        let gone = ask(&w, "card", "delete it").unwrap();
        assert!(gone.gone);
        let after = apply_batch(&w, &gone.ops).unwrap().0;
        assert!(["card", "title", "btn", "btn_t"].iter().all(|i| !after.space("s").unwrap().contains_key(*i)));
        // refused: its place is the layout's, and a width the column overrides changes nothing
        assert!(ask(&w, "title", "move it to the left").unwrap_err().why.contains("layout"));
        assert!(ask(&w, "title", "wider").unwrap_err().why.contains("nothing"));
        // not a quick edit at all
        assert_eq!(ask(&w, "box", "when clicked, add a new task").unwrap_err().kind, "other");
        // valid, but flagged: it would leave the window
        assert!(ask(&w, "box", "move right by 600").unwrap().warn.is_some());
    }
}
