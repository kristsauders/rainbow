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
/// T67: seconds to subtract from a local civil timestamp to reach UTC, from
/// a timezone suffix. `Z`/empty and the numeric `±hh[:]mm` offsets are exact;
/// the US abbreviations map to their standard/daylight offsets. Anything
/// unrecognised, or outside the sane ±14h range, falls back to UTC (0), as
/// before, so a weird feed never misdates a story or overflows the arithmetic.
fn tz_offset_secs(z: &str) -> i64 {
    let z = z.trim();
    if z.is_empty() || z.eq_ignore_ascii_case("z") {
        return 0;
    }
    let sign = match z.as_bytes().first() {
        Some(b'+') => 1_i64,
        Some(b'-') => -1_i64,
        _ => 0,
    };
    if sign != 0 {
        let body = &z[1..];
        let (hh, mm) = if let Some((h, m)) = body.split_once(':') {
            (h.parse().unwrap_or(0), m.parse().unwrap_or(0))
        } else if body.len() >= 2 {
            // +hhmm (e.g. +0000, +0530): first two digits are hours.
            let (h, m) = body.split_at(2);
            (h.parse().unwrap_or(0), m.parse().unwrap_or(0))
        } else {
            (body.parse().unwrap_or(0), 0)
        };
        let off = sign * (hh * 3_600 + mm * 60);
        if off.unsigned_abs() <= 14 * 3_600 {
            off
        } else {
            0
        }
    } else {
        // US zone abbreviations (the card's list), grouped by offset. GMT and
        // UTC are UTC, and anything unrecognised falls back to UTC too, so
        // they all share the 0 wildcard arm.
        match z.to_ascii_uppercase().as_str() {
            "EST" | "CDT" => -18_000, // -5h
            "EDT" => -14_400,         // -4h
            "CST" | "MDT" => -21_600, // -6h
            "MST" | "PDT" => -25_200, // -7h
            "PST" => -28_800,         // -8h
            _ => 0,
        }
    }
}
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
        // T67: peel the trailing timezone (Z or ±hh[:]mm) off the time part
        // and subtract its offset so the stored epoch is UTC.
        let (time_part, tz) = match rest.find(['+', '-', 'Z', 'z']) {
            Some(idx) => rest.split_at(idx),
            None => (rest, ""),
        };
        let (hh, mm) = match time_part.split_once(':') {
            Some((h, r)) => (
                h.parse().unwrap_or(0),
                r.split(':').next().unwrap_or("0").parse().unwrap_or(0),
            ),
            None => (0, 0),
        };
        return Some(days_from_civil(y, m, d) * 86_400 + hh * 3_600 + mm * 60 - tz_offset_secs(tz));
    }
    let tokens: Vec<&str> = s.split_whitespace().collect();
    let mi = tokens.iter().position(|x| MONTHS.contains(x))?;
    // T67: the token after the time is the timezone (GMT/EST/… or ±hhmm).
    let (mon, day, year, time, zone) = if mi > 0 {
        (
            tokens[mi],
            tokens[mi - 1].trim_end_matches(','),
            tokens.get(mi + 1).copied().unwrap_or(""),
            tokens.get(mi + 2).copied().unwrap_or(""),
            tokens.get(mi + 3).copied().unwrap_or(""),
        )
    } else {
        (
            tokens[0],
            tokens.get(1)?.trim_end_matches(','),
            *tokens.get(2)?,
            tokens.get(3).copied().unwrap_or(""),
            tokens.get(4).copied().unwrap_or(""),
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
    Some(days_from_civil(year, m, day) * 86_400 + hh * 3_600 + mm * 60 - tz_offset_secs(zone))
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

/// T84: a structured chart row for the `charts` feature. `sentence` is
/// copied verbatim from the stored text and `label`, `value` and `unit`
/// all appear inside that sentence, so every plotted number traces back
/// to a sentence the article already states. Nothing here is ever drawn
/// as model-authored SVG; the code draws from these rows (T85).
#[derive(Debug, Clone, PartialEq)]
pub struct SpecFigure {
    /// "bars" or "timeline".
    pub kind: String,
    pub label: String,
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

/// H9: comparison-only canonical key for story URLs
/// (`docs/proposals-url-canonicalization-2026-12-30.md`). Lowercases
/// the scheme and host, drops the fragment and one trailing path slash,
/// and removes known tracking query parameters; every other parameter
/// is kept verbatim, in order. Never used for storage or story identity:
/// comparison only, so two real URLs differing only by a stripped
/// parameter would compare equal (the recorded risk; the list is
/// tracking-only to keep that rare). Input that is not an absolute
/// http(s) URL comes back trimmed and otherwise unchanged. Idempotent.
pub fn canonical_compare_key(url: &str) -> String {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let (scheme, rest) = if lower.starts_with("http://") {
        ("http", &trimmed["http://".len()..])
    } else if lower.starts_with("https://") {
        ("https", &trimmed["https://".len()..])
    } else {
        return trimmed.to_string();
    };
    // Authority ends at the first path/query/fragment delimiter.
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest[..auth_end].to_ascii_lowercase();
    let after_auth = &rest[auth_end..];
    // Fragment: everything from the first '#' is dropped.
    let no_fragment = match after_auth.find('#') {
        Some(i) => &after_auth[..i],
        None => after_auth,
    };
    // Path: up to '?'; strip one trailing slash, never the path's case.
    let (path, query) = match no_fragment.find('?') {
        Some(i) => (&no_fragment[..i], Some(&no_fragment[i + 1..])),
        None => (no_fragment, None),
    };
    let path = path.strip_suffix('/').unwrap_or(path);
    let query = query
        .map(|q| {
            q.split('&')
                .filter(|part| {
                    let name = part.split_once('=').map_or(*part, |(n, _)| n);
                    !is_tracking_param(name)
                })
                .collect::<Vec<_>>()
                .join("&")
        })
        .filter(|q| !q.is_empty());
    let mut out = String::with_capacity(trimmed.len());
    out.push_str(scheme);
    out.push_str("://");
    out.push_str(&authority);
    out.push_str(path);
    if let Some(q) = query {
        out.push('?');
        out.push_str(&q);
    }
    out
}

/// Fixed tracking-parameter list (proposal, 2026-12-30). Names match
/// case-insensitively; prefixes cover the `utm_*` and `itm_*` families.
/// Content parameters (`page`, `print`, `amp`, ...) are never listed, so
/// they survive canonicalization verbatim.
fn is_tracking_param(name: &str) -> bool {
    const EXACT: &[&str] = &[
        "fbclid", "gclid", "dclid", "mc_eid", "mc_cid", "mkt_tok", "igshid", "twid", "sgws",
        "sgts", "ncid", "cmpid", "ref_src", "_hsenc", "_hsmi", "__s",
    ];
    let n = name.to_ascii_lowercase();
    EXACT.contains(&n.as_str()) || n.starts_with("utm_") || n.starts_with("itm_")
}

/// Title tokens for the same-event rule: lowercased alphanumeric
/// words of >= 2 chars, stop words dropped, first-seen order kept, no
/// duplicates. The read path and the ingest-time token index must
/// tokenize identically, so this lives in core (shared by the server
/// read path and the store maintenance).
pub fn title_tokens(title: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "a", "an", "of", "in", "on", "to", "for", "and", "with", "at", "by", "from", "is",
        "are", "was", "were", "be", "been", "after", "before", "over", "under", "says", "say",
        "new", "live", "updates", "update", "as", "its", "it", "that", "this", "will", "has",
        "have", "had", "not", "but", "or", "into", "out", "about", "more", "than", "amid", "what",
        "why", "how", "who", "when", "where", "could", "would", "should",
    ];
    let mut out: Vec<String> = Vec::new();
    for word in title.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if word.len() >= 2 && !STOP.contains(&word) && !out.iter().any(|w| w == word) {
            out.push(word.to_string());
        }
    }
    out
}

/// T77: gravity bucket for the adjacency rule (docs/philosophy.md): grave
/// stories never touch light ones, and no more than two grave run in a row.
/// v1 keeps one middle bucket (`Neutral`); the frozen evaluation and the
/// hand-checked fixtures are in docs/eval-gravity-2026-12-31.md. Pure and
/// deterministic: no model, no clock, no I/O — the same input always gets
/// the same bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gravity {
    Grave,
    Neutral,
    Light,
}

/// T77 lexical sets. Whole-token matches only (no substrings), so "deathly"
/// never fires on "death" and "gameplay" never fires on "game". The small
/// inflection set covers the plurals and past tenses a headline actually
/// uses; the curated exceptions in `gravity` are the hand-tuning point.
const GRAVE_WORDS: &[&str] = &[
    "death",
    "deaths",
    "died",
    "killed",
    "earthquake",
    "earthquakes",
    "war",
    "wars",
    "massacre",
    "massacres",
    "suicide",
    "suicides",
    "funeral",
    "funerals",
    "flood",
    "floods",
    "wildfire",
    "wildfires",
];
/// Grave words that are often figurative in tech/game coverage ("crash
/// loop", "disaster patch", "missing feature"). They fire on their own, but
/// the game-context exception below suppresses them.
const SOFT_GRAVE_WORDS: &[&str] = &["crash", "crashes", "disaster", "disasters", "missing"];
/// Context words that make "ceasefire" grave when paired (the card's
/// "ceasefire when paired with casualties"). "death toll" counts through
/// "death"; a bare "toll" (booth, morning toll) is never a casualty word.
const CASUALTY_WORDS: &[&str] = &[
    "dead",
    "death",
    "deaths",
    "died",
    "killed",
    "casualty",
    "casualties",
    "wounded",
    "injured",
    "missing",
];
const LIGHT_WORDS: &[&str] = &[
    "sports",
    "game",
    "games",
    "gaming",
    "festival",
    "festivals",
    "recipe",
    "recipes",
    "cute",
    "pet",
    "pets",
    "comedy",
    "trailer",
    "trailers",
    "album",
    "albums",
    "celebrity",
    "celebrities",
    "meme",
    "memes",
];
const GAME_TOKENS: &[&str] = &["game", "games", "gaming"];

/// T77: classify a story for adjacency ordering. Title tokens drive the
/// classification; the topic is only a weak fallback when the title carries
/// no lexical trigger. Two curated exceptions, checked before the lexical
/// pass (docs/eval-gravity-2026-12-31.md):
/// 1. A game headline (a game/games/gaming token) never classifies grave.
///    "crash"/"disaster"/"missing"/"death" in game coverage describe the
///    game, not a casualty event. Trade-off: a "war game" military headline
///    lands Neutral; adjacency only reorders, nothing is removed. Franchise
///    titles with a grave word and no game token ("Gears of War") are not
///    caught by the lexical rule; the exception list is the tuning point.
/// 2. "ceasefire" is grave only when paired with a casualty word.
pub fn gravity(title: &str, topic: &str) -> Gravity {
    let tokens = gravity_tokens(title);
    if tokens.iter().any(|t| GAME_TOKENS.contains(&t.as_str())) {
        return gravity_light_or_neutral(&tokens, topic);
    }
    let ceasefire = tokens.iter().any(|t| t.as_str() == "ceasefire");
    let casualties = tokens.iter().any(|t| CASUALTY_WORDS.contains(&t.as_str()));
    if tokens.iter().any(|t| GRAVE_WORDS.contains(&t.as_str()))
        || tokens
            .iter()
            .any(|t| SOFT_GRAVE_WORDS.contains(&t.as_str()))
        || (ceasefire && casualties)
    {
        return Gravity::Grave;
    }
    gravity_light_or_neutral(&tokens, topic)
}

fn gravity_light_or_neutral(tokens: &[String], topic: &str) -> Gravity {
    if tokens.iter().any(|t| LIGHT_WORDS.contains(&t.as_str())) {
        return Gravity::Light;
    }
    // The topic is a weak fallback signal: scanned only when the title has
    // no lexical trigger, grave before light.
    let topic_tokens = gravity_tokens(topic);
    if topic_tokens
        .iter()
        .any(|t| GRAVE_WORDS.contains(&t.as_str()))
    {
        return Gravity::Grave;
    }
    if topic_tokens
        .iter()
        .any(|t| LIGHT_WORDS.contains(&t.as_str()))
    {
        return Gravity::Light;
    }
    Gravity::Neutral
}

fn gravity_tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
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
    fn parse_date_applies_timezone_offsets() {
        // T67: ISO offsets and RFC 1123 zone abbreviations are subtracted so
        // the stored epoch is UTC. 2026-12-31 is a Thursday.
        assert_eq!(
            parse_date("2026-12-31T04:00:00+02:00"),
            parse_date("2026-12-31T02:00:00Z")
        );
        assert_eq!(
            parse_date("2026-12-31T04:00:00-05:00"),
            parse_date("2026-12-31T09:00:00Z")
        );
        // Compact +hhmm form and a half-hour offset (rolls to the prior day).
        assert_eq!(
            parse_date("2026-12-31T04:00:00+0200"),
            parse_date("2026-12-31T02:00:00Z")
        );
        assert_eq!(
            parse_date("2026-12-31T04:00:00+05:30"),
            parse_date("2026-12-30T22:30:00Z")
        );
        // RFC 1123: EST is UTC-5, PDT is UTC-7.
        assert_eq!(
            parse_date("Thu, 31 Dec 2026 04:00:00 EST"),
            parse_date("2026-12-31T09:00:00Z")
        );
        assert_eq!(
            parse_date("Thu, 31 Dec 2026 04:00:00 PDT"),
            parse_date("2026-12-31T11:00:00Z")
        );
        // GMT/UTC are unchanged; an unrecognised zone falls back to UTC
        // rather than failing, and an out-of-range offset is ignored, not
        // allowed to overflow.
        assert_eq!(
            parse_date("Thu, 31 Dec 2026 04:00:00 GMT"),
            parse_date("2026-12-31T04:00:00Z")
        );
        assert_eq!(
            parse_date("Thu, 31 Dec 2026 04:00:00 MARS"),
            parse_date("2026-12-31T04:00:00Z")
        );
        assert_eq!(
            parse_date("2026-12-31T04:00:00+25:00"),
            parse_date("2026-12-31T04:00:00Z")
        );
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

    // ---- H9: canonical_compare_key (comparison-only canonicalization) ----

    #[test]
    fn h9_canonical_compare_key_strips_tracking_and_slash() {
        use super::canonical_compare_key as k;
        // Tracking params stripped, content params kept in order.
        assert_eq!(
            k("https://ex.com/a?utm_source=news&utm_medium=email&page=2&fbclid=x1&print=1"),
            "https://ex.com/a?page=2&print=1"
        );
        // Trailing slash stripped; bare host and root match.
        assert_eq!(k("https://ex.com/story/"), "https://ex.com/story");
        assert_eq!(k("https://ex.com/"), "https://ex.com");
        assert_eq!(k("https://ex.com"), "https://ex.com");
        // Scheme and host case folded; path case never touched.
        assert_eq!(k("HTTPS://Ex.COM/Story/1"), "https://ex.com/Story/1");
        // Fragment dropped.
        assert_eq!(k("https://ex.com/a#section"), "https://ex.com/a");
        // Empty query after stripping disappears entirely.
        assert_eq!(k("https://ex.com/a?utm_source=x"), "https://ex.com/a");
        assert_eq!(k("https://ex.com/a?"), "https://ex.com/a");
        // Case-insensitive tracking names; itm_ prefix family.
        assert_eq!(
            k("https://ex.com/a?UTM_Source=x&itm_campaign=y&keep=1"),
            "https://ex.com/a?keep=1"
        );
        // Parameter with no '=' is a name and kept unless tracking.
        assert_eq!(
            k("https://ex.com/a?debug&utm_source=x"),
            "https://ex.com/a?debug"
        );
        // Surrounding whitespace trimmed.
        assert_eq!(k("  https://ex.com/a/  "), "https://ex.com/a");
        // Non-http(s) input comes back trimmed and unchanged.
        assert_eq!(k("ftp://ex.com/a"), "ftp://ex.com/a");
        assert_eq!(k("not a url"), "not a url");
        // Idempotent.
        let once = k("https://Ex.COM/a/?utm_source=x&page=2#f");
        assert_eq!(k(&once), once);
        // Encoding is untouched: values stay verbatim.
        assert_eq!(
            k("https://ex.com/a?q=hello%20world&utm_x=1"),
            "https://ex.com/a?q=hello%20world"
        );
    }

    /// T77: the starter-corpus headlines (the seed fixtures in
    /// rainbow-cli main.rs), hand-checked one by one. See
    /// docs/eval-gravity-2026-12-31.md for the full frozen table.
    #[test]
    fn t77_gravity_starter_corpus_headlines() {
        let cases: &[(&str, &str, Gravity)] = &[
            (
                "Moon landing anniversary prompts new look at lunar samples",
                "science",
                Gravity::Neutral,
            ),
            (
                "City unveils quieter bus fleet after neighbourhood trial",
                "world",
                Gravity::Neutral,
            ),
            (
                "River festival draws record crowds",
                "world",
                Gravity::Light,
            ),
            (
                "Mathematicians close in on a stubborn prime conjecture",
                "math",
                Gravity::Neutral,
            ),
            (
                "Astronomers spot a fast-moving object near the Sun",
                "astronomy",
                Gravity::Neutral,
            ),
            (
                "Schools trial longer reading periods instead of extra homework",
                "education",
                Gravity::Neutral,
            ),
            (
                "Correction: earlier bus story overstated savings",
                "world",
                Gravity::Neutral,
            ),
            (
                "Local orchestra opens free community rehearsals",
                "culture",
                Gravity::Neutral,
            ),
            (
                "New telescope image shows a spiral galaxy in unusual detail",
                "astronomy",
                Gravity::Neutral,
            ),
            (
                "Le marche du matin attire des habitants",
                "world",
                Gravity::Neutral,
            ),
            (
                "Harvest report: grain yields above forecast",
                "world",
                Gravity::Neutral,
            ),
        ];
        for (title, topic, want) in cases {
            assert_eq!(&gravity(title, topic), want, "{title}");
        }
    }

    /// T77: the curated exceptions and the lexical triggers, including the
    /// acceptance cases: no false `grave` on "game", and the "death toll"
    /// nuance (pairing + bare "toll") handled by the exception list.
    #[test]
    fn t77_gravity_curated_exceptions_and_triggers() {
        // Exception 1: a game headline never classifies grave, even with a
        // grave word in the title.
        let game_cases: &[(&str, Gravity)] = &[
            (
                "Games industry layoffs mark a rough quarter",
                Gravity::Light,
            ),
            ("This indie game's crash loop is a disaster", Gravity::Light),
            (
                "How game studios count the death toll of cancelled projects",
                Gravity::Light,
            ),
            (
                "Speedrunners chase records in a brutal gaming marathon",
                Gravity::Light,
            ),
        ];
        for (title, want) in game_cases {
            assert_eq!(&gravity(title, "culture"), want, "{title}");
        }
        // Exception 2: ceasefire is grave only when paired with casualties.
        assert_eq!(
            gravity("Ceasefire holds as aid convoys reach the coast", "world"),
            Gravity::Neutral
        );
        assert_eq!(
            gravity("Ceasefire after clashes: 300 killed in a week", "world"),
            Gravity::Grave
        );
        // "death toll" counts as casualty context for the pairing; a bare
        // "toll" (booth, morning toll) never fires.
        assert_eq!(
            gravity("Ceasefire signed as the death toll is counted", "world"),
            Gravity::Grave
        );
        assert_eq!(
            gravity("Toll booth cameras start Monday", "world"),
            Gravity::Neutral
        );
        // Hard grave triggers, whole tokens only.
        assert_eq!(
            gravity("Earthquake death toll climbs past 1,200", "world"),
            Gravity::Grave
        );
        assert_eq!(
            gravity("Wildfire forces evacuations across the valley", "world"),
            Gravity::Grave
        );
        assert_eq!(
            gravity("Missing hiker found safe after 60 hours", "world"),
            Gravity::Grave
        );
        assert_eq!(
            gravity(
                "Funeral held for the teacher who died saving students",
                "world"
            ),
            Gravity::Grave
        );
        // Substring traps: "deathly" is not "death".
        assert_eq!(
            gravity("A deathly calm settles over the valley", "world"),
            Gravity::Neutral
        );
        // Known limitation, recorded not fixed: a figurative "death toll"
        // outside game coverage still classifies grave (the exception list
        // is the hand-tuning point if it ever reaches the feed).
        assert_eq!(
            gravity("Box office death toll for superhero sequels", "culture"),
            Gravity::Grave
        );
    }

    /// T77: determinism (a pure function gives the same bucket every call)
    /// and the topic fallback rules.
    #[test]
    fn t77_gravity_is_deterministic_and_topic_is_fallback() {
        for _ in 0..3 {
            assert_eq!(
                gravity("Earthquake death toll climbs", "world"),
                Gravity::Grave
            );
            assert_eq!(
                gravity("River festival draws record crowds", "world"),
                Gravity::Light
            );
            assert_eq!(
                gravity("Harvest report: grain yields above forecast", "world"),
                Gravity::Neutral
            );
        }
        // The topic fires only when the title has no lexical trigger.
        assert_eq!(
            gravity("Weekend roundup: scores and fixes", "sports"),
            Gravity::Light
        );
        assert_eq!(gravity("Peace talks resume", "world"), Gravity::Neutral);
        assert_eq!(gravity("Peace talks resume", "conflict"), Gravity::Neutral);
        // grave before light in the topic fallback.
        assert_eq!(gravity("Weekly wrap", "war sports"), Gravity::Grave);
    }
}
