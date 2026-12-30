#![allow(clippy::must_use_candidate)]
//! Extractive figure enrichment (E05): number+unit sentences pulled from stored text.

use rainbow_core::{Figure, esc};

/// Feed metadata never yields figures: "submitted by x to y 5 points |
/// 0 comments" and RSS provenance lines are not content numbers.
fn is_boilerplate(sentence: &str) -> bool {
    let low = sentence.to_lowercase();
    low.contains("submitted by")
        || low.contains("points |")
        || low.contains("comments http")
        || low.contains("this rss feed")
}

pub fn extract_figures(text: &str) -> Vec<Figure> {
    let mut out = Vec::new();
    for sentence in text.split(". ") {
        if is_boilerplate(sentence) {
            continue;
        }
        let words: Vec<&str> = sentence.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            let num: String = w
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '$' || *c == '%')
                .collect();
            if num.chars().any(|c| c.is_ascii_digit()) {
                let unit = words
                    .get(i + 1)
                    .copied()
                    .unwrap_or("")
                    .trim_end_matches([',', ';']);
                let s = sentence.trim().trim_end_matches('.').to_string();
                if !s.is_empty() {
                    out.push(Figure {
                        value: num,
                        unit: unit.to_string(),
                        sentence: s,
                    });
                }
                break; // one figure per sentence keeps figures typed and sourced
            }
        }
    }
    out
}
/// E05 enrichment fallback: figures from the body, enriched with
/// figures from the summary, deduped by source sentence. Every
/// figure stays a verbatim quote from stored text; enrichment
/// never invents a number or a counterclaim.
pub fn enrich_figures(body: &str, summary: &str) -> Vec<Figure> {
    let mut out = extract_figures(body);
    for f in extract_figures(summary) {
        if !out.iter().any(|g| g.sentence == f.sentence) {
            out.push(f);
        }
    }
    out
}
pub fn figures_from(figures: &[Figure]) -> String {
    use std::fmt::Write as _;
    let mut html = String::new();
    for f in figures {
        let _ = write!(
            html,
            "<p class=\"figure\"><strong>{}</strong> {} <span class=\"sr\">Figure from source: {}</span></p>",
            esc(&f.value),
            if f.unit.is_empty() {
                String::new()
            } else {
                format!("{} ", esc(&f.unit))
            },
            esc(&f.sentence)
        );
    }
    html
}
