#![allow(clippy::must_use_candidate)]
#![allow(clippy::missing_errors_doc)]
//! Feed parsing (RSS/JSON) and conservative article extraction.

use rainbow_core::{
    Story, cdata, decode, parse_date, plain_text, split_blocks, strip_tags, tag_inner,
};

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .try_into()
        .unwrap_or(i64::MAX)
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
                    .unwrap_or("")
                    .to_string();
                let content = it.get("content_html").and_then(Value::as_str).map_or_else(
                    || {
                        it.get("content_text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string()
                    },
                    |h| strip_tags(&strip_non_text_blocks(h)),
                );
                let content: String = content.chars().take(8000).collect();
                let summary = plain_text(it.get("summary").and_then(Value::as_str).unwrap_or(""));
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
        let b = cleaned.as_str();
        let title = tag_inner(b, "title").filter(|t| !t.trim().is_empty());
        let Some(title) = title else { continue };
        let url = tag_inner(b, "link")
            .or_else(|| {
                b.split("href=\"")
                    .nth(1)
                    .map(|r| r.split('"').next().unwrap_or("").to_string())
            })
            .unwrap_or_default();
        let raw_body = cdata(b, "content:encoded")
            .or_else(|| tag_inner(b, "content"))
            .or_else(|| tag_inner(b, "description"))
            .or_else(|| tag_inner(b, "summary"))
            .unwrap_or_default();
        let body_text: String = strip_tags(&decode(&raw_body)).chars().take(8000).collect();
        let published = tag_inner(b, "pubDate")
            .or_else(|| tag_inner(b, "published"))
            .or_else(|| tag_inner(b, "updated"))
            .and_then(|d| parse_date(&d))
            .unwrap_or_else(now);
        let summary = plain_text(
            &tag_inner(b, "description")
                .or_else(|| tag_inner(b, "summary"))
                .unwrap_or_default(),
        );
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
        let lower_text = text.to_lowercase();
        let boilerplate = [
            "subscribe",
            "sign up for",
            "cookie policy",
            "newsletter",
            "all rights reserved",
        ];
        if text.chars().count() >= 30
            && text.chars().any(char::is_alphabetic)
            && !boilerplate.iter().any(|b| lower_text.contains(b))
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
