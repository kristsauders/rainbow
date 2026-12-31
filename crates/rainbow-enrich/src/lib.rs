#![allow(clippy::must_use_candidate)]
//! Extractive figure enrichment (E05): number+unit sentences pulled from stored text.

use rainbow_core::{Figure, esc};

/// Feed metadata and provenance never yield figures: "submitted by x to y
/// 5 points | 0 comments", RSS provenance lines, and "Source: …" /
/// "From X via Y" citations are not content numbers. A citation can carry
/// a number (a chemical formula, a paper title) without being a figure.
fn is_boilerplate(sentence: &str) -> bool {
    let low = sentence.trim_start().to_lowercase();
    low.starts_with("source:")
        || (low.starts_with("from ") && low.contains("via"))
        || low.contains("submitted by")
        || low.contains("points |")
        || low.contains("comments http")
        || low.contains("this rss feed")
}

/// A sentence that cites a DOI is provenance, not content: the "10.1095"
/// prefix of "doi:10.1095/bmj" or "<https://doi.org/10.1038/...>" has a
/// clean number shape and would otherwise become a figure with a junk
/// unit. Only explicit DOI markers suppress a sentence (a bare word
/// "doi"/"dois" with trailing punctuation tolerated, or a "doi:"/"doi.org"
/// run inside a word), so surnames ("Doig") and ordinary prose keep their
/// figures. Measured 2026-12-30: zero DOI-ish text in the live store, so
/// this is a preemptive quality guard for science sources whose fetched
/// pages carry citations.
fn is_doi_citation(sentence: &str) -> bool {
    sentence.split_whitespace().any(|w| {
        let w = w.to_lowercase();
        let bare = w.trim_end_matches([',', '.', ';', ':', '!', '?', ')', '(', '"', '\'']);
        bare == "doi" || bare == "dois" || w.contains("doi:") || w.contains("doi.org")
    })
}

/// A figure value must have a number shape: optional `$` prefix and `%`
/// suffix, digits with at most one interior `.` (never leading or
/// trailing). This drops DOI fragments (".1095"), joined decimals
/// ("1.553.09") and scraped currency noise ("$222$") without touching
/// "$1.2"/"40"/"0.4%"/"2026" shapes. A clean "10.1095" DOI prefix also
/// passes shape; the sentence-context guard above is what excludes
/// labeled DOI citations.
fn is_figure_shaped(v: &str) -> bool {
    let v = v.trim_start_matches('$').trim_end_matches('%');
    if v.is_empty() || v.starts_with('.') || v.ends_with('.') {
        return false;
    }
    let mut digits = 0;
    let mut dots = 0;
    for c in v.chars() {
        if c.is_ascii_digit() {
            digits += 1;
        } else if c == '.' {
            dots += 1;
            if dots > 1 {
                return false;
            }
        } else {
            return false;
        }
    }
    digits > 0
}

const WEAK_UNITS: &[&str] = &[
    "the",
    "a",
    "an",
    "of",
    "in",
    "to",
    "for",
    "and",
    "with",
    "at",
    "by",
    "from",
    "as",
    "its",
    "it",
    "that",
    "this",
    "will",
    "has",
    "have",
    "had",
    "not",
    "but",
    "or",
    "into",
    "out",
    "about",
    "more",
    "than",
    "amid",
    "says",
    "say",
    "after",
    "before",
    "over",
    "under",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "anniversary",
    "st",
    "nd",
    "rd",
    "th",
    "their",
    "they",
    "while",
    "both",
    "said",
    "he'll",
    "she'll",
    "moves",
    "bid",
    "list",
];

fn is_weak_unit(unit: &str) -> bool {
    let u = unit.trim().to_lowercase();
    u.chars().next().is_some_and(|c| c.is_ascii_digit()) || WEAK_UNITS.contains(&u.as_str())
}

pub fn extract_figures(text: &str) -> Vec<Figure> {
    let mut out = Vec::new();
    for sentence in text.split(". ") {
        if is_boilerplate(sentence) || is_doi_citation(sentence) {
            continue;
        }
        let words: Vec<&str> = sentence.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            // Reject tokens with letters attached (17th, MQ-9) or other
            // junk; a numeric token must be punctuation/digits/currency only.
            let clean_word =
                w.trim_matches(|c: char| c.is_ascii_punctuation() && c != '$' && c != '%');
            if clean_word
                .chars()
                .any(|c| c.is_ascii_alphabetic() || c == '/' || c == ':')
            {
                continue;
            }
            let num: String = w
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '$' || *c == '%')
                .collect();
            // A sentence period after the number is punctuation, not part
            // of the value ("met in 2024." yields 2024, not "2024.").
            let num = num.trim_end_matches('.');
            if !num.chars().any(|c| c.is_ascii_digit()) {
                continue;
            }
            if !is_figure_shaped(num) {
                // Not a number shape: not a figure; keep scanning the
                // sentence for a real one.
                continue;
            }
            let unit = words
                .get(i + 1)
                .copied()
                .unwrap_or("")
                .trim_matches(|c: char| c.is_ascii_punctuation());
            if is_weak_unit(unit) {
                continue;
            }
            let s = sentence.trim().trim_end_matches('.').to_string();
            if !s.is_empty() {
                out.push(Figure {
                    value: num.to_string(),
                    unit: unit.to_string(),
                    sentence: s,
                });
            }
            break; // one figure per sentence keeps figures typed and sourced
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
    // Up to four source sentences, always visible so a number is never a
    // meaningless row of digits detached from what it describes.
    for f in figures.iter().take(4) {
        let _ = write!(
            html,
            "<p class=\"figure\"><strong>{}</strong> {} <span class=\"figure-src\">{}</span></p>",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provenance_sentences_never_yield_figures() {
        // A citation sentence is not content, even when it carries a number
        // (an EarthSky "Source: Detection of CH 2 NH …" line once yielded a
        // "2 NH" figure from the chemical formula, and its source sentence
        // quoted the whole citation).
        let cite = "Methanimine helps build life. Source: Detection of CH 2 NH on Titan Via ALMA Via Astrobiology. The board met in 2024.";
        let figs = extract_figures(cite);
        assert_eq!(figs.len(), 1, "only the content figure survives");
        assert_eq!(figs[0].value, "2024");
        // "From X via Y" provenance drops too.
        let from = "Sales rose 5 percent. From the bureau via the feed, a summary line.";
        let figs2 = extract_figures(from);
        assert_eq!(figs2.len(), 1);
        assert_eq!(figs2[0].value, "5");
        // A sentence that merely mentions sources mid-sentence is content.
        let legit = "The report's author cited 40 studies.";
        let figs3 = extract_figures(legit);
        assert_eq!(figs3.len(), 1);
        assert_eq!(figs3[0].value, "40");
    }

    #[test]
    fn weak_units_and_attached_letters_are_not_figures() {
        let text = "The statement marked the 17th anniversary on December 30, 2009 and showed an MQ-9 drone after 40 days of fighting.";
        let figs = extract_figures(text);
        assert_eq!(figs.len(), 1, "{figs:?}");
        assert_eq!(figs[0].value, "40");
        assert_eq!(figs[0].unit, "days");
    }

    #[test]
    fn sweeping_stored_figure_sentences_filters_common_junk_units() {
        // Real sentences observed in a 2026-12-30 live sweep of story pages.
        let text = "From 2024 to 2025, their reported climate pollution jumped 18% and 25%, respectively. \
                    Ron DeSantis (49%) both jumped above Trump Jr. \
                    Next up was politicians, 41% said yes. \
                    Since his 2020 bid, Buttigieg has been campaigning. \
                    The 11-track set made the best Latin albums of 2026 list. \
                    Greg Abbott lost by 7 points.";
        let figs = extract_figures(text);
        let pairs: Vec<(&str, &str)> = figs
            .iter()
            .map(|f| (f.value.as_str(), f.unit.as_str()))
            .collect();
        assert!(
            pairs.contains(&("7", "points")),
            "real figure survives: {pairs:?}"
        );
        assert!(
            !pairs
                .iter()
                .any(|(_, u)| ["their", "both", "said", "bid", "list"].contains(u)),
            "common junk units filtered: {pairs:?}"
        );
    }

    #[test]
    fn figure_values_must_have_a_number_shape() {
        // DOI fragments, joined decimals and scraped currency noise are
        // not figures; a well-shaped number later in the sentence still
        // is (the scan continues past a malformed token).
        let text = "The DOI fragment .1095 and joined 1.553.09 plus $222$ noise are not figures. Sales rose 5 percent.";
        let figs = extract_figures(text);
        assert_eq!(figs.len(), 1, "only the real figure survives");
        assert_eq!(figs[0].value, "5");
        // Legitimate shapes survive unchanged.
        let figs2 = extract_figures(
            "Costs were $1.2 million. 40 buses ran. Inflation hit 0.4%. The year was 2026.",
        );
        let got: Vec<&str> = figs2.iter().map(|f| f.value.as_str()).collect();
        assert!(
            got.contains(&"$1.2")
                && got.contains(&"40")
                && got.contains(&"0.4%")
                && got.contains(&"2026"),
            "legitimate shapes kept: {got:?}"
        );
    }

    #[test]
    fn doi_citation_sentences_never_yield_figures() {
        // Preemptive guard (2026-12-30): a clean "10.1095" DOI prefix
        // passes the number shape, so labeled DOI citations are skipped
        // by sentence context. Zero DOI-ish text in the live store at
        // measurement time; science sources whose fetched pages carry
        // citations are the exposure.
        let cited = "The study's DOI is 10.1095/bmj and the sample was 40. See https://doi.org/10.1038/s41586-020 for details, 5 sites tested. The DOI, 10.1126/science, was registered in 2020.";
        assert!(
            extract_figures(cited).is_empty(),
            "DOI sentences yield nothing"
        );
        // Surnames and ordinary prose keep their figures.
        let named = "Doig said the total reached 40.";
        let figs = extract_figures(named);
        assert_eq!(figs.len(), 1);
        assert_eq!(figs[0].value, "40");
        // A bare measurement that happens to look DOI-ish without a
        // marker is still a figure (context, not shape, decides).
        let plain = "The reading was 10.1095 on the second pass.";
        let figs2 = extract_figures(plain);
        assert_eq!(figs2.len(), 1);
        assert_eq!(figs2[0].value, "10.1095");
    }
}
