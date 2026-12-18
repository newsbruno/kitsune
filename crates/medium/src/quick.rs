//! Quick edits from the command line: what the small model reads in a sentence about one part, the
//! operations it proposes, and the kernel's check of them; and `learn`, which trains the model and says
//! how well it reads sentences it has not seen.
use super::*;

/// The edits this person confirmed in the window, kept beside the world; the model learns from them.
pub fn own_examples() -> Vec<medium_quick::Example> {
    let file = db_path().parent().unwrap_or(std::path::Path::new(".")).join("quick-examples.tsv");
    std::fs::read_to_string(file).map(|t| medium_quick::parse_examples(&t)).unwrap_or_default()
}

/// The checked edit for a sentence, or why there is none.
pub fn read(w: &medium_kernel::World, space: &str, id: &str, sentence: &str) -> Result<medium_quick::Quick, medium_quick::Pass> {
    medium_quick::model_with(&own_examples());
    let fonts = medium_render::Fonts::system();
    medium_quick::propose(w, space, id, sentence, &fonts, &medium_kernel::Ambient::default())
}

pub fn quick(a: &J) -> Result<String, Reject> {
    let need = || usage("quick SPACE ID \"what to change\" [--apply]");
    let (space, id) = (a["space"].as_str().ok_or_else(need)?, a["id"].as_str().ok_or_else(need)?);
    let text = a["text"].as_str().filter(|t| !t.trim().is_empty()).ok_or_else(need)?;
    let mut store = open()?;
    let (rev, w) = store.read()?;
    w.space(space)?;
    let started = std::time::Instant::now();
    medium_quick::model_with(&own_examples());
    let trained = started.elapsed();
    let started = std::time::Instant::now();
    let answer = read(&w, space, id, text);
    let took = started.elapsed();
    let micros = |d: std::time::Duration| (d.as_secs_f64() * 1e6).round() / 1000.0;
    Ok(match answer {
        Err(p) => json!({"quick": false, "read": p.kind, "sure": (p.sure * 100.0).round() / 100.0, "why": p.why, "next": "an agent takes it: ./medium intend", "ms": {"model": micros(trained), "edit": micros(took)}}),
        Ok(q) => {
            let before = audit(&w, space).ok().and_then(|r| r["problems"].as_u64()).unwrap_or(0);
            let after = medium_kernel::apply_batch(&w, &q.ops).ok().and_then(|(n, _)| audit(&n, space).ok()).and_then(|r| r["problems"].as_u64()).unwrap_or(0);
            let mut out = json!({"quick": true, "read": q.kind, "sure": (q.reading.sure * 100.0).round() / 100.0, "amount": medium_quick::AMOUNTS[q.reading.amount], "explain": q.explain, "ops": q.ops, "layout_problems": {"before": before, "after": after}, "ms": {"model": micros(trained), "edit": micros(took)}});
            if let Some(wn) = &q.warn {
                out["warn"] = json!(wn);
            }
            if a["apply"] == true {
                let done = store.commit(&json!({"base": rev, "author": "quick", "note": format!("{id}: {} · \"{}\"", q.explain, text.chars().take(80).collect::<String>()), "ops": q.ops}))?;
                out["revision"] = json!(done.revision);
            }
            out
        }
    }
    .to_string())
}

pub fn learn(a: &J) -> Result<String, Reject> {
    let own = own_examples();
    let started = std::time::Instant::now();
    let set = medium_quick::training_set(&own);
    let made = started.elapsed();
    let started = std::time::Instant::now();
    let m = medium_quick::Model::train(&set, 6, 11);
    let trained = started.elapsed();
    let unseen = medium_quick::teach::sentences(4000, 991);
    let started = std::time::Instant::now();
    let mut out = json!({"trained_on": set.len(), "from_this_person": own.len(), "seconds": {"writing_the_sentences": (made.as_secs_f64() * 1000.0).round() / 1000.0, "training": (trained.as_secs_f64() * 1000.0).round() / 1000.0},
        "own_sentences_not_trained_on": medium_quick::score(&m, &unseen, medium_quick::SURE, false)});
    out["microseconds_a_sentence"] = json!((started.elapsed().as_secs_f64() * 1e6 / unseen.len() as f64).round());
    out["own_sentences_not_trained_on"].as_object_mut().map(|o| o.remove("wrong"));
    if let Some(file) = a["files"][0].as_str() {
        let text = std::fs::read_to_string(file).map_err(|e| Reject::new("storage", format!("{file}: {e}")))?;
        let test = medium_quick::parse_examples(&text);
        if test.is_empty() {
            return Err(Reject::new("empty", "no labelled lines: kind<TAB>amount<TAB>colour<TAB>sentence"));
        }
        out["test_file"] = medium_quick::score(&m, &test, medium_quick::SURE, false);
        // the same, counting an edit as right when it would make the same change (a set value, either direction)
        out["test_file_same_edit"] = medium_quick::score(&m, &test, medium_quick::SURE, true);
        // how the choice of "sure enough" trades wrong edits against work left to the agent
        out["by_threshold"] = J::Array([0.3f32, 0.4, 0.5, 0.55, 0.6, 0.7, 0.8, 0.9].iter().map(|t| {
            let s = medium_quick::score(&m, &test, *t, true);
            json!({"sure": t, "acted_on": s["acted_on"], "right_when_acted_on": s["right_when_acted_on"], "wrong_edits_per_100_sentences": s["wrong_edits_per_100_sentences"], "simple_edits_left_to_the_agent": s["simple_edits_left_to_the_agent"]})
        }).collect());
        // typing: at each letter typed, is the preview already right, wrong, or not shown?
        let (mut letters, mut shown_right, mut shown_wrong, mut first_right) = (0usize, 0usize, 0usize, vec![]);
        for (s, l) in test.iter().filter(|(_, l)| l[0] as usize != medium_quick::OTHER) {
            let chars: Vec<char> = s.chars().collect();
            let mut first = None;
            for n in 1..=chars.len() {
                let r = m.read(&chars[..n].iter().collect::<String>());
                letters += 1;
                if r.kind != medium_quick::OTHER && r.sure >= medium_quick::SURE {
                    if r.kind == l[0] as usize {
                        shown_right += 1;
                        first.get_or_insert(n as f64 / chars.len() as f64);
                    } else {
                        shown_wrong += 1;
                    }
                }
            }
            if let Some(f) = first {
                first_right.push(f);
            }
        }
        first_right.sort_by(f64::total_cmp);
        let pct = |a: usize, b: usize| (a as f64 * 1000.0 / b.max(1) as f64).round() / 10.0;
        out["while_typing"] = json!({"letters": letters, "preview_right": pct(shown_right, letters), "preview_wrong": pct(shown_wrong, letters), "no_preview": pct(letters - shown_right - shown_wrong, letters),
            "right_preview_first_appears_at_share_of_sentence_median": first_right.get(first_right.len() / 2).map(|v| (v * 100.0).round() / 100.0)});
    }
    Ok(serde_json::to_string_pretty(&out).unwrap_or_default())
}
