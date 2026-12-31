#![allow(clippy::must_use_candidate)]
//! Core types and pure text/date helpers shared by every crate.

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Escape for HTML, then render the only markdown model output uses:
/// `**bold**` -> `<strong>`. Escaping happens first, so nothing else in the
/// text can become markup; an unpaired `**` stays literal.
pub fn esc_md(s: &str) -> String {
    let escaped = esc(s);
    let mut out = String::with_capacity(escaped.len());
    let mut rest = escaped.as_str();
    while let Some(start) = rest.find("**") {
        out.push_str(&rest[..start]);
        rest = &rest[start + 2..];
        if let Some(end) = rest.find("**") {
            out.push_str("<strong>");
            out.push_str(&rest[..end]);
            out.push_str("</strong>");
            rest = &rest[end + 2..];
        } else {
            out.push_str("**");
            out.push_str(rest);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

pub fn esc_js(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace('\n', " ")
}

pub fn strip_tags(s: &str) -> String {
    // Unwrap CDATA sections first so their text survives tag stripping.
    let mut unwrapped = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("<![CDATA[") {
        unwrapped.push_str(&rest[..i]);
        let after = &rest[i + 9..];
        if let Some(j) = after.find("]]>") {
            unwrapped.push_str(&after[..j]);
            rest = &after[j + 3..];
        } else {
            unwrapped.push_str(after);
            rest = "";
        }
    }
    unwrapped.push_str(rest);
    let chars: Vec<char> = unwrapped.chars().collect();
    let mut out = String::new();
    let mut in_tag = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if !in_tag && c == '<' {
            // Only treat `<` as markup when a tag name, closing slash,
            // comment or declaration follows. Plain comparisons like
            // `x < 5` must survive untouched.
            let next = chars.get(i + 1).copied();
            if next.is_some_and(|n| n.is_ascii_alphabetic() || n == '/' || n == '!' || n == '?') {
                in_tag = true;
                out.push(' ');
            } else {
                out.push('<');
            }
        } else if in_tag && c == '>' {
            in_tag = false;
            out.push(' ');
        } else if !in_tag {
            out.push(c);
        }
        i += 1;
    }
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // Tag-boundary spaces must not detach punctuation: "para ." -> "para.".
    let mut fixed = String::with_capacity(joined.len());
    for c in joined.chars() {
        if matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '%') && fixed.ends_with(' ')
        {
            fixed.pop();
        }
        fixed.push(c);
    }
    fixed
}

pub fn decode_numeric(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&'
            && i + 2 < bytes.len()
            && bytes[i + 1] == b'#'
            && let Some(semi) = s[i + 2..].find(';')
            && semi <= 9
        {
            let body = &s[i + 2..i + 2 + semi];
            let cp = if let Some(hex) = body.strip_prefix(['x', 'X']) {
                u32::from_str_radix(hex, 16).ok()
            } else {
                body.parse::<u32>().ok()
            };
            if let Some(c) = cp.and_then(char::from_u32) {
                out.push(c);
                i += semi + 3;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap_or('\u{fffd}');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn decode(s: &str) -> String {
    let basic = s
        .replace("&nbsp;", " ")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "…")
        .replace("&lsquo;", "‘")
        .replace("&rsquo;", "’")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    decode_numeric(&basic)
}
/// Publisher text to plain display text: decode entities, drop markup,
/// collapse whitespace. Safe to render through `esc()` afterwards.
/// Publisher text to plain display text: decode entities, drop markup,
/// collapse whitespace. Safe to render through `esc()` afterwards.
pub fn plain_text(s: &str) -> String {
    strip_tags(&decode(&decode(s)))
}

/// Sentence-aware lead truncation for cards: keep whole sentences while
/// they fit; never cut mid-sentence when a boundary exists within the
/// limit. A sentence-boundary cut reads as a complete thought (no
/// ellipsis); a word-boundary fallback gets the ellipsis.
pub fn truncate_lead(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let limit = max.min(chars.len());
    // Last sentence end (terminator followed by whitespace or EOS) that
    // leaves at least 60 chars, so a stub never leads.
    let mut cut = None;
    for i in (0..limit).rev() {
        if i >= 60 && matches!(chars[i], '.' | '!' | '?' | '…') {
            let next = chars.get(i + 1);
            if next.is_none_or(|c| c.is_whitespace()) {
                cut = Some(i + 1);
                break;
            }
        }
    }
    let mut end = limit;
    let mut ellipsis = true;
    if let Some(e) = cut {
        end = e;
        ellipsis = false;
    } else {
        while end > 0 && !chars[end - 1].is_whitespace() {
            end -= 1;
        }
        if end == 0 {
            end = limit;
        }
    }
    let head: String = chars[..end].iter().collect();
    let head = head.trim_end();
    if ellipsis {
        format!("{head}…")
    } else {
        head.to_string()
    }
}

pub fn truncate_words(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    let trimmed = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", trimmed.trim_end_matches([' ', ',', ';', ':']))
}

pub fn tag_inner(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let rest = &xml[start..];
    let gt = rest.find('>')?;
    let inner_start = start + gt + 1;
    let end = xml[inner_start..].find(&close)? + inner_start;
    Some(decode(&strip_tags(&xml[inner_start..end])))
}

pub fn cdata(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let gt = xml[start..].find('>')? + start + 1;
    let close = format!("</{tag}>");
    let end = xml[gt..].find(&close)? + gt;
    Some(decode(&xml[gt..end]))
}

pub fn split_blocks(xml: &str, open: &str, close: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = xml;
    while let Some(i) = rest.find(open) {
        if let Some(j) = rest[i..].find(close) {
            out.push(rest[i..i + j + close.len()].to_string());
            rest = &rest[i + j + close.len()..];
        } else {
            break;
        }
    }
    out
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// Parse "Mon 02 Dec 2026 10:30:00 GMT" / "2026-12-02T10:30:00Z" / "Dec 2, 2026".
#[allow(clippy::many_single_char_names)]
pub fn parse_date(s: &str) -> Option<i64> {
    let s = s.trim();
    if let Some((date, rest)) = s.split_once('T')
        && date.contains('-')
        && rest
            .chars()
            .next()
            .is_some_and(|c: char| c.is_ascii_digit())
    {
        let (y, md) = date.split_once('-')?;
        let (m, d) = md.split_once('-')?;
        let (y, m, d): (i64, i64, i64) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
        // G27: feeds are external input; out-of-range components would
        // overflow days_from_civil (debug builds panic, release wraps).
        if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return None;
        }
        let (hh, mm, _ss) = match rest.split_once(':') {
            Some((h, r)) => (
                h.parse().unwrap_or(0),
                r.split(':').next().unwrap_or("0").parse().unwrap_or(0),
                (),
            ),
            None => (0, 0, ()),
        };
        return Some(days_from_civil(y, m, d) * 86_400 + hh * 3_600 + mm * 60);
    }
    let tokens: Vec<&str> = s.split_whitespace().collect();
    let mi = tokens.iter().position(|x| MONTHS.contains(x))?;
    let (mon, day, year, time) = if mi > 0 {
        (
            tokens[mi],
            tokens[mi - 1].trim_end_matches(','),
            tokens.get(mi + 1).copied().unwrap_or(""),
            tokens.get(mi + 2).copied().unwrap_or(""),
        )
    } else {
        (
            tokens[0],
            tokens.get(1)?.trim_end_matches(','),
            *tokens.get(2)?,
            tokens.get(3).copied().unwrap_or(""),
        )
    };
    let m = i64::try_from(MONTHS.iter().position(|x| *x == mon)? + 1).ok()?;
    let (day, year): (i64, i64) = (day.parse().ok()?, year.parse().ok()?);
    // G27: same range guard as the ISO branch.
    if !(1..=9999).contains(&year) || !(1..=31).contains(&day) {
        return None;
    }
    let (hh, mm) = time.split_once(':').map_or((0, 0), |(h, r)| {
        (
            h.parse().unwrap_or(0),
            r.split(':').next().unwrap_or("0").parse().unwrap_or(0),
        )
    });
    Some(days_from_civil(year, m, day) * 86_400 + hh * 3_600 + mm * 60)
}

#[derive(Clone)]
pub struct Story {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub summary: String,
    pub body: String,
    pub source: String,
    pub topic: String,
    pub lang: String,
    pub published: i64,
    pub significance: i64,
    pub independent: i64,
    pub revision: i64,
    pub corrected: bool,
}

/// E05: typed numeric figures extracted from stored text only. Each
/// figure keeps its source sentence as the text equivalent; nothing
/// is invented or model-generated here.
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub value: String,
    pub unit: String,
    pub sentence: String,
}

pub fn keywords(q: &str) -> Vec<String> {
    q.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| w.len() > 2)
        .collect()
}

/// Small English stopword list for question-driven ranking. These words
/// carry no topic signal and, as substring matches, hit nearly every
/// story ("with" especially), drowning out content terms. Mirrors the
/// list evaluated in `scripts/eval_ask.py`; keep the two in sync.
const STOPWORDS: [&str; 77] = [
    "about", "after", "all", "also", "and", "any", "are", "before", "been", "becomes", "being",
    "but", "can", "could", "did", "do", "does", "each", "for", "from", "gets", "gives", "had",
    "has", "have", "happened", "here", "how", "into", "just", "many", "more", "most", "much",
    "not", "now", "one", "only", "other", "out", "over", "own", "per", "said", "same", "should",
    "says", "some", "such", "than", "that", "the", "their", "them", "then", "there", "they",
    "this", "tell", "told", "too", "very", "via", "was", "were", "what", "when", "where", "which",
    "who", "why", "will", "with", "would", "you", "your", "yours",
];

/// `keywords()` minus English stopwords: the terms a question should
/// actually be ranked on (`docs/eval-ask-2026-12-30.md`). The len>2 rule
/// stays, so short content words ("ai", "us") are still dropped — a
/// known, measured limitation, not a regression.
pub fn content_keywords(q: &str) -> Vec<String> {
    keywords(q)
        .into_iter()
        .filter(|w| !STOPWORDS.contains(&w.as_str()))
        .collect()
}

/// E03: split stored text into ordered, ear-friendly script segments.
/// URLs and citation marks are removed; no voice impersonation.
pub fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_keywords_drops_english_stopwords() {
        // Question terms lose stopwords, keep content words; the len>2
        // rule stays (docs/eval-ask-2026-12-30.md).
        let q = "What happened with the Google AI model theft?";
        assert_eq!(
            content_keywords(q),
            vec![
                "google".to_string(),
                "model".to_string(),
                "theft".to_string()
            ]
        );
        // keywords() itself is unchanged (embeddings/search rely on it).
        assert_eq!(
            keywords(q),
            vec![
                "what", "happened", "with", "the", "google", "model", "theft"
            ]
        );
        // Punctuation trimming and stopword filtering compose.
        assert_eq!(content_keywords("The, who, did!"), Vec::<String>::new());
    }

    #[test]
    fn truncate_lead_keeps_whole_sentences_when_a_boundary_fits() {
        // A sentence ending past the 60-char floor: cut there, no ellipsis.
        let s = format!(
            "{} done. More text follows that must not show.",
            "x".repeat(70)
        );
        let out = truncate_lead(&s, 100);
        assert!(out.ends_with("done."), "{out}");
        assert!(!out.contains('…'), "a complete sentence reads clean");
        // No usable boundary: word-boundary fallback with an ellipsis.
        let flat = "word ".repeat(20);
        let cut = truncate_lead(&flat, 40);
        assert!(cut.ends_with('…') && cut.chars().count() <= 41, "{cut}");
        // Short enough: unchanged.
        assert_eq!(truncate_lead("all of it", 100), "all of it");
    }

    #[test]
    fn parse_date_short_month_inputs_return_none_without_panicking() {
        // A malformed feed date that starts with a month name used to index
        // tokens[1]/tokens[2] and panic the ingest thread.
        for bad in ["May", "Dec 2026", "Mar,", "Jan 2", "   "] {
            assert_eq!(parse_date(bad), None, "bad date {bad:?}");
        }
        assert!(parse_date("Dec 2, 2026").is_some());
        assert!(parse_date("Mon, 02 Dec 2026 10:30:00 GMT").is_some());
        assert!(parse_date("2026-12-02T10:30:00Z").is_some());
    }

    #[test]
    fn esc_md_renders_only_bold_and_escapes_everything_else() {
        assert_eq!(
            esc_md("**Lemmy.world:** a repost"),
            "<strong>Lemmy.world:</strong> a repost"
        );
        assert_eq!(
            esc_md("**Claims the sources agree on** (shared text)"),
            "<strong>Claims the sources agree on</strong> (shared text)"
        );
        // Escaping happens first: markup in the text can never become HTML.
        assert_eq!(
            esc_md("<script>alert(1)</script>"),
            "&lt;script&gt;alert(1)&lt;/script&gt;"
        );
        assert_eq!(esc_md("a <b> **c**"), "a &lt;b&gt; <strong>c</strong>");
        // An unpaired `**` stays literal.
        assert_eq!(esc_md("half **open"), "half **open");
        assert_eq!(esc_md(""), "");
    }
}
