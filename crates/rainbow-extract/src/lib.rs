#![allow(clippy::must_use_candidate)]
#![allow(clippy::missing_errors_doc)]
//! Feed parsing (RSS/JSON) and conservative article extraction.

use rainbow_core::{
    Story, cdata, decode, parse_date, plain_text, split_blocks, strip_tags, tag_inner,
    truncate_lead,
};

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .try_into()
        .unwrap_or(i64::MAX)
}

/// Atom entries carry their story URL on a self-closing `<link href="..."/>`
/// child (rel="alternate", or no rel). Escaped HTML inside `<content>` can
/// also hold `href="..."`, so the URL must come from a real `<link` tag and
/// never from the first href in the entry: a publisher's "search engines are
/// changing" banner once keyed 1,300+ revisions of unrelated articles under
/// one Google preferences URL.
fn atom_entry_link(entry: &str) -> Option<String> {
    let mut plain = None;
    let mut rest = entry;
    while let Some(i) = rest.find("<link") {
        let after = &rest[i..];
        // A real element: `<link` followed by whitespace, `/` or `>`
        // (never `<linked…` or another tag that merely starts alike).
        let boundary = after
            .chars()
            .nth(5)
            .is_some_and(|c| c.is_whitespace() || c == '/' || c == '>');
        let end = after.find('>')?;
        let tag = after[..end].to_string();
        rest = &after[end..];
        if !boundary {
            continue;
        }
        let attr = |key: &str| {
            tag.split(key)
                .nth(1)
                .and_then(|r| r.split('"').next().map(str::to_string))
        };
        let Some(href) = attr("href=\"") else {
            continue;
        };
        let href = decode(&href).trim().to_string();
        if !(href.starts_with("http://") || href.starts_with("https://")) {
            continue;
        }
        let rel = attr("rel=\"").unwrap_or_default();
        if rel == "alternate" {
            return Some(href);
        }
        if rel.is_empty() && plain.is_none() {
            plain = Some(href);
        }
    }
    plain
}
use serde_json::Value;

/// I05: personalization-free significance baseline. Major-event markers raise
/// the score, capped at 100; nothing here reads taste or preferences.
pub fn score_significance(title: &str, body: &str) -> i64 {
    let hay = format!("{} {}", title.to_lowercase(), body.to_lowercase());
    // I05: no marker, no significance. A base of 5 made every story
    // "substantive" and disabled feed_order's filler drop.
    let mut score: i64 = 0;
    for (marker, pts) in [
        ("ceasefire", 40),
        ("earthquake", 40),
        ("war", 30),
        ("invade", 35),
        ("election", 30),
        ("president", 15),
        ("prime minister", 15),
        ("summit", 15),
        ("breakthrough", 20),
        ("nobel", 25),
        ("deadline", 10),
        ("explosion", 30),
        ("flood", 20),
        ("wildfire", 20),
        ("pandemic", 35),
    ] {
        if hay.contains(marker) {
            score += pts;
        }
    }
    score.clamp(0, 100)
}

/// F17: the bare "Comments" placeholder Hacker News and Lobsters use to
/// describe a link submission (a link to the discussion, no article
/// text): `strip_tags` leaves just the word. Exact match only, so
/// legitimate sentences that merely contain the word are untouched.
pub fn is_comments_placeholder(b: &str) -> bool {
    b.eq_ignore_ascii_case("comments")
}

/// F17: the Reddit/Lemmy feed lead-in "submitted by <user> to <community>
/// N points | M comments ..." is volatile boilerplate — the counts change
/// on every fetch, and storing them raw made every re-fetch a revision.
/// Drops everything through the " comments" label (within the first 250
/// chars, matching the render-time rule) plus a bare leading URL, which
/// the story page already offers as "Open original". Text without the
/// shape is returned unchanged.
pub fn strip_submitted_by_lead_in(b: &str) -> String {
    let trimmed = b.trim_start();
    // T45/F1: fold ASCII only. Unicode `to_lowercase()` can change byte
    // length (e.g. `İ` -> `i` + combining dot), which shifts the offsets of
    // the ASCII markers below and panics when slicing feed-controlled text.
    // ASCII folding keeps every byte offset identical to the original.
    let low = trimmed.to_ascii_lowercase();
    if !low.starts_with("submitted by") {
        return b.to_string();
    }
    let Some(i) = low.find(" comments") else {
        return b.to_string();
    };
    if i >= 250 {
        return b.to_string();
    }
    let mut rest = trimmed[i + 9..].trim_start().to_string();
    if rest.starts_with("http") || rest.starts_with("www.") {
        rest = match rest.find(char::is_whitespace) {
            Some(j) => rest[j..].trim_start().to_string(),
            None => String::new(),
        };
    }
    rest
}

/// F17: parse-time feed-boilerplate normalization applied to stored
/// bodies and summaries so the stored text stays stable across fetches:
/// the volatile lead-in drops with its changing counts, and the bare
/// "Comments" placeholder becomes empty. Title-dependent shapes (the
/// Politico "lead image" item) stay render-time only.
pub fn normalize_feed_text(text: &str) -> String {
    let stripped = strip_submitted_by_lead_in(text);
    if is_comments_placeholder(&stripped) {
        return String::new();
    }
    stripped
}

#[allow(clippy::too_many_lines)]
pub fn parse_feed(body: &str, source_name: &str, topic: &str) -> Vec<Story> {
    let mut out = vec![];
    if body.trim_start().starts_with('{') {
        if let Ok(v) = serde_json::from_str::<Value>(body)
            && let Some(items) = v.get("items").and_then(Value::as_array)
        {
            for it in items.iter().take(100) {
                let title = it
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if title.is_empty() {
                    continue;
                }
                let url = it
                    .get("url")
                    .and_then(Value::as_str)
                    .map_or("", str::trim)
                    .to_string();
                let content = it.get("content_html").and_then(Value::as_str).map_or_else(
                    || {
                        it.get("content_text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    },
                    // T66: content_html carries HTML entities (&amp;, &#8217;,
                    // …); decode them after stripping tags, as the RSS branch
                    // does, so the stored body shows real characters instead of
                    // raw entity text.
                    |h| {
                        decode(&strip_tags(&strip_read_more_anchors(
                            &strip_non_text_blocks(h),
                        )))
                    },
                );
                // Sentence-aware cap: a long body ends at a sentence
                // boundary, not mid-word (a bare char cut left the tail
                // of every capped story dangling mid-clause).
                let content = truncate_lead(&normalize_feed_text(&content), 8000);
                let summary = normalize_feed_text(&plain_text(&strip_read_more_anchors(
                    it.get("summary").and_then(Value::as_str).unwrap_or(""),
                )));
                let lang = it
                    .get("language")
                    .and_then(Value::as_str)
                    .unwrap_or("en")
                    .to_string();
                let sig = score_significance(&title, &content);
                out.push(Story {
                    id: 0,
                    url,
                    title,
                    summary,
                    body: content,
                    source: source_name.to_string(),
                    topic: topic.to_string(),
                    lang,
                    published: it
                        .get("date_published")
                        .and_then(Value::as_str)
                        .and_then(parse_date)
                        .unwrap_or_else(now),
                    significance: sig,
                    independent: 1,
                    revision: 1,
                    corrected: false,
                });
            }
        }
        return out;
    }
    // RSS item / Atom entry
    let blocks = if body.contains("<item") {
        split_blocks(body, "<item", "</item>")
    } else {
        split_blocks(body, "<entry", "</entry>")
    };
    // Bounded breadth: at most 100 items per feed fetch.
    for b in blocks.iter().take(100) {
        // Feed items can embed inline <script>/<style>/<noscript>/<svg> (chart
        // widgets, trackers, icons). strip_tags keeps the text between tags, so
        // those would leak into the stored body/summary as JavaScript; removing
        // the blocks from the item before any field extraction keeps every field
        // (content:encoded, content, description, summary) clean.
        let cleaned = strip_non_text_blocks(b);
        // Drop navigational "Read more" link labels before any field
        // extraction, so neither the body nor the (tag-stripped) summary
        // keeps the anchor text.
        let cleaned = strip_read_more_anchors(&cleaned);
        let cleaned = strip_read_more_label_blocks(&cleaned);
        let b = cleaned.as_str();
        let title = tag_inner(b, "title").filter(|t| !t.trim().is_empty());
        let Some(title) = title else { continue };
        // Titles carry HTML entities some feeds leave encoded: a live
        // MIT-TR title's &#8217; rendered as literal "&#8217;" through
        // esc(). plain_text decodes (and strips any markup), matching
        // the summary/body path; the JSON-feed title is plain text by
        // spec and stays as-is.
        let title = plain_text(&title);
        if title.trim().is_empty() {
            continue;
        }
        let url = tag_inner(b, "link")
            .or_else(|| atom_entry_link(b))
            .unwrap_or_default();
        // Trim surrounding whitespace (feeds sometimes pad the link); the
        // identity key must be the exact URL the publisher gave.
        let url = url.trim().to_string();
        let raw_body = cdata(b, "content:encoded")
            .or_else(|| tag_inner(b, "content"))
            .or_else(|| tag_inner(b, "description"))
            .or_else(|| tag_inner(b, "summary"))
            .unwrap_or_default();
        let body_text: String =
            truncate_lead(&normalize_feed_text(&strip_tags(&decode(&raw_body))), 8000);
        let published = tag_inner(b, "pubDate")
            .or_else(|| tag_inner(b, "published"))
            .or_else(|| tag_inner(b, "updated"))
            .and_then(|d| parse_date(&d))
            .unwrap_or_else(now);
        let summary = normalize_feed_text(&plain_text(
            &tag_inner(b, "description")
                .or_else(|| tag_inner(b, "summary"))
                .unwrap_or_default(),
        ));
        let lang = b
            .split("xml:lang=\"")
            .nth(1)
            .and_then(|r| r.split('"').next().map(str::to_string))
            .unwrap_or_else(|| "en".into());
        let sig = score_significance(&title, &body_text);
        out.push(Story {
            id: 0,
            url,
            title,
            summary,
            body: body_text,
            source: source_name.to_string(),
            topic: topic.to_string(),
            lang,
            published,
            significance: sig,
            independent: 1,
            revision: 1,
            corrected: false,
        });
    }
    out
}

/// Remove "Read more:" label paragraphs and the related-headline link
/// paragraph that follows them (`EarthSky` digest shape: `<p>Read
/// more:</p><p><a>Headline</a></p>`). The label is navigational; the
/// headline is a related-article link, not this story's prose. A label
/// with anything other than a lone-anchor paragraph after it is still
/// dropped (the label itself is never article text).
fn strip_read_more_label_blocks(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    let mut drop_next_anchor_para = false;
    while i < html.len() {
        let Some(rel) = lower[i..].find("<p") else {
            out.push_str(&html[i..]);
            break;
        };
        let start = i + rel;
        let after = start + 2;
        // Element boundary: "<p " or "<p>", so <pre>/<picture> survive.
        let Some(next) = html[after..].chars().next() else {
            out.push_str(&html[i..]);
            break;
        };
        if next != '>' && !next.is_whitespace() {
            out.push_str(&html[i..after]);
            i = after;
            continue;
        }
        let Some(gt_rel) = html[after..].find('>') else {
            out.push_str(&html[i..]);
            break;
        };
        let inner_start = after + gt_rel + 1;
        let Some(end_rel) = lower[inner_start..].find("</p>") else {
            out.push_str(&html[i..]);
            break;
        };
        let inner_end = inner_start + end_rel + 4;
        let inner = &html[inner_start..inner_start + end_rel];
        out.push_str(&html[i..start]);
        let text = plain_text(inner).trim().to_lowercase();
        let bare = text.trim_end_matches([':', '.', '!']).trim();
        if bare == "read more" {
            drop_next_anchor_para = true;
            i = inner_end;
            continue;
        }
        if drop_next_anchor_para {
            drop_next_anchor_para = false;
            if is_single_anchor_para(inner) {
                i = inner_end;
                continue;
            }
        }
        out.push_str(&html[start..inner_end]);
        i = inner_end;
    }
    out
}

/// True when a paragraph's content is exactly one `<a>` element and no
/// other text (a related-headline link paragraph).
fn is_single_anchor_para(inner: &str) -> bool {
    let lower = inner.to_ascii_lowercase();
    if lower.matches("</a>").count() != 1 {
        return false;
    }
    let Some(a_open_rel) = lower.find("<a") else {
        return false;
    };
    let after_open = a_open_rel + 2;
    if !lower[after_open..]
        .chars()
        .next()
        .is_none_or(|c| c == '>' || c.is_whitespace())
    {
        return false;
    }
    let Some(gt_rel) = lower[after_open..].find('>') else {
        return false;
    };
    let inner_start = after_open + gt_rel + 1;
    let Some(close_rel) = lower[inner_start..].find("</a>") else {
        return false;
    };
    let inner_end = inner_start + close_rel + 4;
    // Everything outside the anchor must be whitespace.
    let outside = format!("{}{}", &inner[..a_open_rel], &inner[inner_end..]);
    plain_text(&outside).trim().is_empty()
}

/// Remove navigational link labels: `<a>` elements whose anchor text
/// starts with "read more" (`EarthSky`'s "Read more: …" related links,
/// generic "Read more" labels). The story page already links the
/// original, and a related-link label is not article prose. Article text
/// that merely contains the words is untouched; only whole anchor
/// elements drop, and an anchor without a closing tag is kept (safe).
fn strip_read_more_anchors(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        let Some(rel) = lower[i..].find("<a") else {
            out.push_str(&html[i..]);
            break;
        };
        let start = i + rel;
        let after = start + 2;
        // Element boundary: "<a " or "<a>", so <abbr>/<article> survive.
        let Some(next) = html[after..].chars().next() else {
            out.push_str(&html[i..]);
            break;
        };
        if next != '>' && !next.is_whitespace() {
            out.push_str(&html[i..after]);
            i = after;
            continue;
        }
        let Some(gt_rel) = html[after..].find('>') else {
            out.push_str(&html[i..]);
            break;
        };
        let inner_start = after + gt_rel + 1;
        let Some(close_rel) = lower[inner_start..].find("</a>") else {
            out.push_str(&html[i..]);
            break;
        };
        let inner_end = inner_start + close_rel + 4;
        let inner = &html[inner_start..inner_start + close_rel];
        let text = plain_text(inner).trim().to_lowercase();
        out.push_str(&html[i..start]);
        if !text.starts_with("read more") {
            out.push_str(&html[start..inner_end]);
        }
        i = inner_end;
    }
    out
}

/// Remove an element and its content (script/style/noscript/svg) by name.
pub fn strip_html_block(html: &str, tag: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::new();
    let mut i = 0;
    while i < html.len() {
        let Some(rel) = lower[i..].find(&open) else {
            out.push_str(&html[i..]);
            break;
        };
        let start = i + rel;
        let after = start + open.len();
        let boundary = html[after..]
            .chars()
            .next()
            .is_none_or(|c| c == '>' || c.is_whitespace());
        if !boundary {
            out.push_str(&html[i..after]);
            i = after;
            continue;
        }
        out.push_str(&html[i..start]);
        if let Some(cend) = lower[after..].find(&close) {
            i = after + cend + close.len();
        } else {
            i = html.len();
        }
    }
    out
}

/// Blocks whose content is never visible article prose. A feed body sometimes
/// embeds a full page or a chart widget with inline `<script>` / `<style>`;
/// `strip_tags` removes the tags but keeps the text between them, which would
/// leak JavaScript into the stored body. Removing these blocks first — as
/// `extract_article` already does for fetched pages — keeps feed text clean.
/// The tags are disjoint, so removal order does not matter.
fn strip_non_text_blocks(html: &str) -> String {
    let mut out = html.to_string();
    for tag in ["script", "style", "noscript", "svg"] {
        out = strip_html_block(&out, tag);
    }
    out
}

/// Non-prose paragraph patterns: newsletter signup lines, photo-credit
/// captions, bylines the page renders twice back-to-back (a link's
/// unhyphenated and hyphenated variants), and publisher furniture
/// (social-follow prompts, video-player captions, site-nav lines,
/// content warnings, production credits, localised link blocks). Every
/// pattern is evidenced from the live store (2026-12-30): a doubled AP
/// byline (story 505), "update by email" signup lines (`EarthSky`
/// 741-745), a "(file photo)" caption (523), and a scan of all 38
/// fetched articles confirming the furniture shapes below hit only
/// boilerplate (20 paragraphs, 8 articles, zero prose hits). Prose
/// paragraphs stay — the doubled phrase needs >= 3 words per side, so
/// ordinary repetition in prose (and single agency mentions in leads)
/// never trip it.
pub fn is_boilerplate_paragraph(text: &str) -> bool {
    const BOILERPLATE: [&str; 7] = [
        "subscribe",
        "sign up for",
        "cookie policy",
        "newsletter",
        "all rights reserved",
        "update by email",
        ", external for more news",
    ];
    let lower = text.to_lowercase();
    if BOILERPLATE.iter().any(|b| lower.contains(b)) {
        return true;
    }
    // Photo-credit captions.
    if lower.contains("(file photo)") {
        return true;
    }
    // Social-follow prompts: "Follow us on Twitter ..., on Facebook
    // at ..., or on Instagram at ...".
    if lower.contains("follow us on")
        && ["twitter", "facebook", "instagram"]
            .iter()
            .any(|p| lower.contains(p))
    {
        return true;
    }
    // Video-player captions: "Video, 00:02:32 ...". The digit + colon
    // shape never occurs in prose ("a video, 0 of which ... watched"
    // has no colon and stays).
    if let Some(idx) = lower.find("video, ") {
        let rest = &lower[idx + "video, ".len()..];
        if rest.starts_with(|c: char| c.is_ascii_digit()) && rest.contains(':') {
            return true;
        }
    }
    // Publisher furniture with stable anchors: content warnings and
    // production credits.
    if lower.starts_with("warning: this story contains")
        || lower.starts_with("additional reporting:")
    {
        return true;
    }
    // Localised link blocks: "Latest <city> News & Headlines".
    if lower.starts_with("latest ") && lower.ends_with("news & headlines") {
        return true;
    }
    // The same phrase rendered back-to-back: first k words equal the
    // last k words, k >= 3, bounded total length.
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() >= 6 && words.len() <= 40 {
        let half = words.len() / 2;
        for k in 3..=half {
            if words[..k] == words[words.len() - k..] {
                return true;
            }
        }
    }
    false
}

/// Conservative paragraph extraction from a cleaned HTML block.
pub fn extract_paragraphs(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while let Some(rel) = lower[i..].find("<p") {
        let start = i + rel;
        let after = start + 2;
        let Some(next) = html[after..].chars().next() else {
            break;
        };
        if next != '>' && !next.is_whitespace() {
            i = after;
            continue;
        }
        let Some(gt_rel) = html[after..].find('>') else {
            break;
        };
        let inner_start = after + gt_rel + 1;
        let Some(end_rel) = lower[inner_start..].find("</p>") else {
            break;
        };
        let inner = &html[inner_start..inner_start + end_rel];
        let text = plain_text(inner);
        if text.chars().count() >= 30
            && text.chars().any(char::is_alphabetic)
            && !is_boilerplate_paragraph(&text)
            && !out.iter().any(|p| p == &text)
        {
            out.push(text);
        }
        i = inner_start + end_rel + 4;
    }
    out
}

/// T07: extract main article text conservatively. Prefers `<article>`,
/// otherwise scans `<p>` blocks after removing scripts/styles/navigation.
/// Returns None when there is not enough real prose, so callers fall back
/// to the publisher's feed description instead of showing nav clutter.
pub fn extract_article(html: &str) -> Option<String> {
    let mut cleaned = strip_non_text_blocks(html);
    for tag in ["nav", "header", "footer", "aside"] {
        cleaned = strip_html_block(&cleaned, tag);
    }
    // Drop comments.
    while let Some(start) = cleaned.find("<!--") {
        let Some(end) = cleaned[start + 4..].find("-->") else {
            cleaned.truncate(start);
            break;
        };
        cleaned.replace_range(start..start + 4 + end + 3, " ");
    }
    // Drop navigational "Read more" link labels before paragraph
    // extraction; their anchor text would otherwise join the prose.
    let cleaned = strip_read_more_anchors(&cleaned);
    let cleaned = strip_read_more_label_blocks(&cleaned);
    let lower = cleaned.to_ascii_lowercase();
    let scope = if let (Some(a), Some(b)) = (lower.find("<article"), lower.rfind("</article>")) {
        if b > a { &cleaned[a..b] } else { &cleaned }
    } else {
        &cleaned
    };
    let paras = extract_paragraphs(scope);
    let mut out = String::new();
    for p in paras {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        let room = 12_000usize.saturating_sub(out.chars().count());
        if room == 0 {
            break;
        }
        if p.chars().count() > room {
            out.extend(p.chars().take(room));
            break;
        }
        out.push_str(&p);
    }
    let words = out.split_whitespace().count();
    if out.chars().count() < 120 || words < 20 {
        return None;
    }
    Some(out)
}

/// Owner 2027-01-01: the lead image a feed card may show. Priority:
/// `og:image:secure_url`, `og:image`, `twitter:image`, then the first
/// ordinary `<img src>` (data: URIs and svg skipped, since the server only
/// ever re-encodes and serves jpeg/png/webp/avif stills). Returns the URL
/// as written; the caller resolves a relative one against the page URL.
pub fn extract_lead_image(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    for key in ["og:image:secure_url", "og:image", "twitter:image"] {
        let mut i = 0;
        while let Some(rel) = lower[i..].find(key) {
            let at = i + rel;
            // walk back to the '<' of the tag that carries the key
            let Some(tag_start) = lower[..at].rfind('<') else {
                break;
            };
            let Some(tag_rel_end) = lower[tag_start..].find('>') else {
                break;
            };
            let tag_end = tag_start + tag_rel_end;
            let tag = &lower[tag_start..=tag_end];
            let orig = &html[tag_start..=tag_end];
            if tag.contains("content=")
                && let Some(v) = attr_value(orig, "content")
            {
                let v = v.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
            i = at + key.len();
        }
    }
    let mut i = 0;
    while let Some(rel) = lower[i..].find("<img") {
        let start = i + rel;
        let Some(tag_end) = lower[start..].find('>') else {
            break;
        };
        let orig = &html[start..=(start + tag_end)];
        if let Some(src) = attr_value(orig, "src") {
            let s = src.trim();
            let sl = s.to_ascii_lowercase();
            // `sl` is already lowercased, so the extension check is
            // case-insensitive by construction.
            #[allow(clippy::case_sensitive_file_extension_comparisons)]
            if !s.is_empty() && !sl.starts_with("data:") && !sl.ends_with(".svg") {
                return Some(s.to_string());
            }
        }
        i = start + 4;
    }
    None
}

/// One `attr="value"` pair from a tag fragment. Quoted values only;
/// unquoted HTML is not something the lead-image scan needs to trust.
fn attr_value<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let a = lower.find(attr)?;
    let rest = &tag[a + attr.len()..].trim_start();
    let rest = rest.strip_prefix('=')?;
    let rest = rest.trim_start();
    let q = rest.chars().next()?;
    if q == '"' || q == '\'' {
        let end = rest[1..].find(q)?;
        Some(&rest[1..=end])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lead_image_prefers_og_tags_then_first_img() {
        // og:image wins over an earlier twitter:image and over body imgs.
        let html = r#"<html><head><meta name="twitter:image" content="https://ex.com/tw.jpg"><meta property="og:image" content="https://ex.com/og.jpg"></head><body><img src="https://ex.com/body.jpg"></body></html>"#;
        assert_eq!(
            extract_lead_image(html),
            Some("https://ex.com/og.jpg".to_string())
        );
        // secure_url beats plain og:image.
        let html2 = r#"<meta property="og:image" content="https://ex.com/plain.jpg"><meta property="og:image:secure_url" content="https://ex.com/secure.jpg">"#;
        assert_eq!(
            extract_lead_image(html2),
            Some("https://ex.com/secure.jpg".to_string())
        );
        // No og/twitter: first ordinary img, data: and svg skipped.
        let html3 = r#"<body><img src="data:image/png;base64,AAAA"><img src="/icon.svg"><img src="https://ex.com/first.jpg"></body>"#;
        assert_eq!(
            extract_lead_image(html3),
            Some("https://ex.com/first.jpg".to_string())
        );
        // Nothing at all.
        assert_eq!(
            extract_lead_image("<html><body><p>no images</p></body></html>"),
            None
        );
    }

    #[test]
    fn atom_entry_link_comes_from_the_link_element_not_content_hrefs() {
        // Shape of a live Chalkbeat entry (2026-12-30): the real URL sits on a
        // self-closing <link href>; the escaped content carries a banner
        // anchor first, which used to become the story URL.
        let entry = "<entry><published>2026-12-29T23:09:44+00:00</published><title>Whitmer opts Michigan into federal tax credit</title><content type=\"html\">&lt;p&gt;&lt;a href=\"https://www.google.com/preferences/source?q=chalkbeat.org\"&gt;clicking here&lt;/a&gt;&lt;/p&gt;Gov. Gretchen Whitmer has opted Michigan into the Federal Scholarship Tax Credit.&lt;/p&gt;</content><link href=\"https://www.chalkbeat.org/michigan/2026/12/29/whitmer-federal-scholarship-tax-credit/\"/></entry>";
        let stories = parse_feed(
            &format!(
                "<?xml version=\"1.0\"?><feed xmlns=\"http://www.w3.org/2005/Atom\">{entry}</feed>"
            ),
            "Chalkbeat",
            "education",
        );
        assert_eq!(stories.len(), 1);
        assert_eq!(
            stories[0].url,
            "https://www.chalkbeat.org/michigan/2026/12/29/whitmer-federal-scholarship-tax-credit/"
        );
        assert!(stories[0].body.contains("Gretchen Whitmer"));
        assert!(!stories[0].body.contains("google.com/preferences"));
    }

    #[test]
    fn feed_urls_are_trimmed_in_all_three_formats() {
        let rss = parse_feed(
            "<rss><channel><item><title>RSS</title><link>  https://ex.com/rss  </link><description>Body text.</description></item></channel></rss>",
            "S",
            "world",
        );
        assert_eq!(rss[0].url, "https://ex.com/rss");
        let atom = parse_feed(
            "<feed><entry><title>Atom</title><link href=\"  https://ex.com/atom  \"/><content>Body text.</content></entry></feed>",
            "S",
            "world",
        );
        assert_eq!(atom[0].url, "https://ex.com/atom");
        let json = parse_feed(
            r#"{"items":[{"title":"JSON","url":"  https://ex.com/json  ","content_text":"Body text."}]}"#,
            "S",
            "world",
        );
        assert_eq!(json[0].url, "https://ex.com/json");
    }

    #[test]
    fn atom_entry_link_prefers_alternate_then_plain_and_ignores_others() {
        let alt = "<entry><link rel=\"self\" href=\"https://ex.com/feed\"/><link rel=\"enclosure\" href=\"https://ex.com/a.mp3\"/><link rel=\"alternate\" type=\"text/html\" href=\"https://ex.com/a\"/></entry>";
        assert_eq!(atom_entry_link(alt).as_deref(), Some("https://ex.com/a"));
        let plain = "<entry><link rel=\"edit\" href=\"https://ex.com/e\"/><link href=\"https://ex.com/p\"/></entry>";
        assert_eq!(atom_entry_link(plain).as_deref(), Some("https://ex.com/p"));
        let none =
            "<entry><content>&lt;a href=\"https://x.example/c\"&gt;c&lt;/a&gt;</content></entry>";
        assert_eq!(
            atom_entry_link(none),
            None,
            "content hrefs are never a story URL"
        );
        assert_eq!(
            atom_entry_link("<entry><linked href=\"https://ex.com/z\"/></entry>"),
            None,
            "a look-alike tag is not a link element"
        );
    }

    #[test]
    fn f17_volatile_boilerplate_normalizes_to_stable_text() {
        // The Lemmy/Reddit feed lead-in carries counts that change on
        // every fetch (R1: 45 stories churned on vote-count boilerplate
        // alone). After normalization two fetches with different counts
        // produce byte-identical bodies.
        let feed = |points: &str, comments: &str| {
            format!(
                "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>Src</title><link>https://ex.com</link><description>d</description><item><title>Post</title><link>https://ex.com/p/1</link><pubDate>Wed, 30 Dec 2026 10:00:00 +0000</pubDate><description>submitted by alice to !c@lemmy.world {points} points | {comments} comments\nhttps://lemmy.world/post/1\nThe reactor trip was planned and the backup systems performed as designed.</description></item></channel></rss>"
            )
        };
        let a = parse_feed(&feed("5", "3"), "Src", "world");
        let b = parse_feed(&feed("12", "7"), "Src", "world");
        assert_eq!(a.len(), 1);
        assert_eq!(b.len(), 1);
        assert_eq!(a[0].body, b[0].body, "counts must not reach stored text");
        assert!(
            a[0].body.starts_with("The reactor trip"),
            "the real text survives: {:?}",
            a[0].body
        );
        assert!(!a[0].body.contains("lemmy.world"), "the bare link drops");
        assert_eq!(a[0].summary, b[0].summary);
    }

    #[test]
    fn f17_comments_placeholder_and_look_alikes() {
        assert!(is_comments_placeholder("Comments"));
        assert!(is_comments_placeholder("comments"));
        assert!(!is_comments_placeholder("Comments: read the thread"));
        assert!(!is_comments_placeholder(""));
        // The lead-in only drops when the shape is present near the start.
        assert_eq!(
            strip_submitted_by_lead_in("submitted by x to y 1 points | 2 comments"),
            ""
        );
        assert_eq!(
            strip_submitted_by_lead_in("No lead-in here"),
            "No lead-in here"
        );
        assert_eq!(
            strip_submitted_by_lead_in(&format!(
                "submitted by x to y {} comments",
                "z".repeat(300)
            )),
            format!("submitted by x to y {} comments", "z".repeat(300)),
            "a far-away ' comments' label is not the boilerplate"
        );
        // Link-only submission: the whole remainder is the bare URL.
        assert_eq!(
            strip_submitted_by_lead_in(
                "submitted by x to y 0 points | 0 comments\nhttps://ex.com/p"
            ),
            ""
        );
        // The live Lemmy.world shape (the revision-storm source): lead-in
        // with a space-separated trailing URL. The counts churn on every
        // fetch, so the whole lead-in + URL must drop, leaving the post text
        // (here: nothing after the URL, so empty).
        assert_eq!(
            strip_submitted_by_lead_in(
                "submitted by Corvidae to politics 71 points | 7 comments https://lemmy.world/post/1"
            ),
            ""
        );
        // Same shape with real post text after the URL: only the volatile
        // lead-in and URL drop, the text survives.
        assert_eq!(
            strip_submitted_by_lead_in(
                "submitted by x to y 71 points | 7 comments https://ex.com/p The actual post text."
            ),
            "The actual post text."
        );
    }

    #[test]
    fn f17_feed_items_store_clean_text_end_to_end() {
        // A link-only HN-style item ("Comments" description) stores an
        // empty body, and an RSS item whose description is exactly the
        // placeholder normalizes the same way.
        let xml = "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>HN</title><link>https://ex.com</link><description>d</description>\
<item><title>Link only</title><link>https://news.ycombinator.com/item?id=1</link><pubDate>Wed, 30 Dec 2026 10:00:00 +0000</pubDate><description>Comments</description></item>\
<item><title>Real</title><link>https://ex.com/r</link><pubDate>Wed, 30 Dec 2026 10:00:00 +0000</pubDate><description>Some substantive reporting about the event.</description></item>\
</channel></rss>";
        let stories = parse_feed(xml, "HN", "world");
        assert_eq!(stories.len(), 2);
        assert_eq!(stories[0].body, "", "the placeholder stores empty");
        assert_eq!(stories[0].summary, "");
        assert_eq!(
            stories[1].body,
            "Some substantive reporting about the event."
        );
    }
}
