#![allow(clippy::must_use_candidate)]
//! Extractive figure enrichment (E05): number+unit sentences pulled from stored text.

use rainbow_core::{Figure, SpecFigure, esc};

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
        // J1 (audit 2026-12-30): photo captions and credits are not
        // content numbers. Live example (story 2013): "(Samuel Corum/
        // Getty Images) Rural Health The Medicaid cuts ..." fused a
        // credit, a section heading and prose into one "figure".
        || low.contains("getty images")
        || low.contains("shutterstock")
        || low.contains("ap photo")
        || low.contains("photo credit")
        || low.contains("courtesy of")
        || low.starts_with("reuters")
        || low.starts_with("photo:")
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
    // J1 audit 2026-12-30: "type 2 diabetes" yielded a junk "2 diabetes"
    // figure on a science story.
    "diabetes",
    // J1 live sweep: "jumped 18% and 25%, respectively" yielded "25%
    // respectively"; respectively is never a unit.
    "respectively",
];

fn is_weak_unit(unit: &str) -> bool {
    let u = unit.trim().to_lowercase();
    u.chars().next().is_some_and(|c| c.is_ascii_digit()) || WEAK_UNITS.contains(&u.as_str())
}

/// J1 (audit 2026-12-30): a bare four-digit year followed by a noun is a
/// date modifier, not a figure ("2028 EVs and solar ... offset between
/// 64% and 79%", "2030 target", "2025 Republican lawmakers celebrate ...").
/// A year is only the point of a figure when the sentence is short and the
/// year stands alone ("The year was 2026.", "The board met in 2024."); in
/// longer prose a trailing "... in July 2025" is a date, so it drops too.
fn is_year_modifier(value: &str, unit: &str, word_count: usize) -> bool {
    if value.starts_with('$') || value.ends_with('%') {
        return false;
    }
    let Ok(y) = value.parse::<i64>() else {
        return false;
    };
    if !(1900..=2099).contains(&y) {
        return false;
    }
    if !unit.trim().is_empty() {
        return true;
    }
    word_count > 8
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
            if is_year_modifier(num, unit, words.len()) {
                continue;
            }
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

/// T84: read a string field that may arrive as a JSON string or number.
/// Numbers are stringified so a numeric `value` still has to appear
/// verbatim in its sentence.
fn spec_field(row: &serde_json::Value, key: &str) -> Option<String> {
    let v = row.get(key)?;
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    if let Some(n) = v.as_i64() {
        return Some(n.to_string());
    }
    v.as_f64().map(|n| n.to_string())
}

/// T84: pull the JSON array out of a model reply, tolerating a markdown
/// code fence and any prose before or after the array.
fn spec_json_array(reply: &str) -> Option<Vec<serde_json::Value>> {
    let mut text = reply.trim();
    if let Some(rest) = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
    {
        text = rest;
    }
    if let Some(rest) = text.strip_suffix("```") {
        text = rest;
    }
    let start = text.find('[')?;
    let end = text.rfind(']')?;
    if end <= start {
        return None;
    }
    serde_json::from_str(&text[start..=end]).ok()
}

/// T84: parse the model's chart JSON reply and keep only fully grounded
/// rows. A row is accepted only when:
/// - `type` is "bars" or "timeline";
/// - `sentence` appears verbatim in `body`; and
/// - `label` and `value` each appear in that sentence (and `unit` too,
///   when it is not empty).
///
/// Malformed JSON (or no JSON at all) yields an empty vec, so the caller
/// falls back to the extractive sentences. No number reaches the spec
/// unless the article itself states it, which is why the code can draw
/// charts from these rows without ever trusting a model-authored figure.
pub fn extract_figure_spec(reply: &str, body: &str) -> Vec<SpecFigure> {
    let Some(arr) = spec_json_array(reply) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|row| {
            let kind = row.get("type")?.as_str()?;
            if kind != "bars" && kind != "timeline" {
                return None;
            }
            let label = spec_field(row, "label")?;
            let value = spec_field(row, "value")?;
            let unit = spec_field(row, "unit").unwrap_or_default();
            let sentence = spec_field(row, "sentence")?;
            if label.is_empty() || value.is_empty() || sentence.is_empty() {
                return None;
            }
            if !body.contains(sentence.as_str()) {
                return None;
            }
            if !sentence.contains(label.as_str()) || !sentence.contains(value.as_str()) {
                return None;
            }
            if !unit.is_empty() && !sentence.contains(unit.as_str()) {
                return None;
            }
            Some(SpecFigure {
                kind: kind.to_string(),
                label,
                value,
                unit,
                sentence,
            })
        })
        .collect()
}

/// T85: parse stored spec rows (grounded at write time by
/// `extract_figure_spec`) back into `SpecFigure`s for the read path. The
/// rows were validated when written, so this only reshapes them. Returns
/// None for anything that is not a JSON array, so the caller keeps the
/// typed-sentence fallback rather than guessing.
pub fn spec_rows_from_json(text: &str) -> Option<Vec<SpecFigure>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let arr = v.as_array()?;
    let mut out = Vec::new();
    for row in arr {
        let kind = row.get("type")?.as_str()?.to_string();
        let label = spec_field(row, "label").unwrap_or_default();
        let value = spec_field(row, "value").unwrap_or_default();
        let unit = spec_field(row, "unit").unwrap_or_default();
        let sentence = spec_field(row, "sentence").unwrap_or_default();
        out.push(SpecFigure {
            kind,
            label,
            value,
            unit,
            sentence,
        });
    }
    Some(out)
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
                .any(|(_, u)| ["their", "both", "said", "bid", "list", "respectively"].contains(u)),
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
    fn j1_year_modifiers_captions_and_credits_are_not_figures() {
        // Exact shapes from the 2026-12-30 live-page audit (stories
        // 208, 2013, 680): year + noun modifiers, a photo caption with a
        // trailing year, a fused credit/heading sentence and a "type 2
        // diabetes" junk unit.
        let text = "2028 EVs and solar and wind power are expected to offset between 64% and 79% of the emissions associated with increasing power demand. \
                    2030 target Meanwhile, Meta's emissions soared 45% over last year's. \
                    2 diabetes Author and researcher Richard Mackenzie specialises in human metabolism and type 2 diabetes. \
                    2025 Republican lawmakers celebrate as Trump signs the One Big Beautiful Bill Act into law in July 2025 \
                    $137 billion (Samuel Corum/Getty Images) Rural Health The Medicaid cuts are expected to reduce coverage.";
        assert_eq!(
            extract_figures(text).len(),
            0,
            "audit shapes yield nothing: {:?}",
            extract_figures(text)
        );
        // Short sentences where the year is the point still are figures.
        let figs = extract_figures("The board met in 2024.");
        assert_eq!(figs.len(), 1);
        assert_eq!(figs[0].value, "2024");
        // A year with a real unit-like word is still skipped; a currency
        // amount that happens to look like a year is not.
        assert_eq!(
            extract_figures("Spending hit 2026 dollars last quarter.").len(),
            0
        );
        let figs2 = extract_figures("Debt reached $2026 million in total.");
        assert_eq!(figs2.len(), 1, "currency shape survives: {figs2:?}");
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
