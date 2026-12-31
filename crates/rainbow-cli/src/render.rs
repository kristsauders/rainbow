//! Presentation seam (G19 step 3, moved verbatim out of main.rs): feed
//! cards, catch-up digest, day markers, relative time and the page shell.

use crate::{
    CSS, JS, PAGE_SIZE, Story, changed_since_read, clean_summary, config_entries, dedupe_versions,
    feed_order_with, gists_for, linkify_urls, load_stories_lite, meta_line, read_map, topic_deltas,
    url_encode,
};
use rainbow_config::ui_defaults_from;
use rainbow_core::{MONTHS, esc, plain_text, truncate_lead};
use rusqlite::Connection;

/// Distinct topics with live story counts, busiest first.
/// Topic tiles for /topics: each topic with its live story count and the
/// newest headline (id + title), so the page shows what is inside a topic at
/// a glance instead of a bare list. Ordered by count, then name.
pub(crate) fn topic_tiles(conn: &Connection) -> Vec<(String, i64, i64, String)> {
    let mut out = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT s1.topic, COUNT(*) AS n,
                (SELECT s2.id FROM stories s2 WHERE s2.topic = s1.topic
                 ORDER BY s2.published DESC, s2.id DESC LIMIT 1) AS latest_id,
                (SELECT s2.title FROM stories s2 WHERE s2.topic = s1.topic
                 ORDER BY s2.published DESC, s2.id DESC LIMIT 1) AS latest_title
         FROM stories s1 GROUP BY s1.topic ORDER BY n DESC, s1.topic ASC",
    ) && let Ok(rows) = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, Option<i64>>(2)?.unwrap_or(0),
            r.get::<_, Option<String>>(3)?.unwrap_or_default(),
        ))
    }) {
        out = rows.flatten().collect();
    }
    out
}

/// Topic browse view: one topic's stories in the same learned order as
/// the feed, paginated by offset. A browse list like search, not a
/// sealed feed: the pinning invariant belongs to the main feed only.
pub(crate) fn topic_feed_html(conn: &Connection, topic: &str, pg: usize, now_ts: i64) -> String {
    let deltas = topic_deltas(conn);
    let ordered: Vec<Story> =
        feed_order_with(load_stories_lite(conn), |t| *deltas.get(t).unwrap_or(&0))
            .into_iter()
            .filter(|s| s.topic == topic)
            .collect();
    let total = ordered.len();
    let ids: Vec<i64> = ordered.iter().map(|s| s.id).collect();
    let gists = gists_for(conn, &ids);
    let reads = read_map(conn);
    let mut cards = String::new();
    for (i, s) in ordered
        .iter()
        .skip((pg - 1).saturating_mul(PAGE_SIZE))
        .take(PAGE_SIZE)
        .enumerate()
    {
        cards.push_str(&card_inner(
            s,
            now_ts,
            i == 0 && pg == 1,
            false,
            gists.get(&s.id).map(String::as_str),
            changed_since_read(&reads, s),
        ));
    }
    if total == 0 {
        cards = format!(
            "<p class=\"empty\">No stories tagged {} yet. They appear here as sources publish them.</p>",
            esc(topic)
        );
    }
    let head = format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">{}</h1><p>{} {} · <a href=\"/topics\">all topics</a> · <a href=\"/feed\">full feed</a></p></div>",
        esc(topic),
        total,
        if total == 1 { "story" } else { "stories" }
    );
    format!(
        "{head}{cards}{}",
        pager_html(pg, total > pg.saturating_mul(PAGE_SIZE), topic)
    )
}

/// G15: feed cards with day dividers. `ref_day` is the frozen visit day
/// (the "Today" anchor, so sealed pages keep their dividers); `prev_day`
/// is the day of the last card rendered on the previous page, so infinite
/// scroll does not repeat a divider when a page starts mid-day. Stories
/// without a published date carry no day and break no chain.
pub(crate) fn render_feed_cards(
    conn: &Connection,
    stories: &[Story],
    now_ts: i64,
    ref_day: i64,
    prev_day: Option<i64>,
) -> String {
    let stories = dedupe_versions(conn, stories.to_vec());
    let ids: Vec<i64> = stories.iter().map(|s| s.id).collect();
    let gists = gists_for(conn, &ids);
    let reads = read_map(conn);
    let mut out = String::new();
    let mut prev = prev_day;
    for (i, s) in stories.iter().enumerate() {
        if s.published > 0 {
            let day = unix_day_local(s.published);
            if prev.is_none_or(|p| p != day) {
                let _ = std::fmt::Write::write_fmt(
                    &mut out,
                    format_args!(
                        "<div class=\"day-marker\">{}</div>",
                        day_label(day, ref_day)
                    ),
                );
            }
            prev = Some(day);
        }
        out.push_str(&card_inner(
            s,
            now_ts,
            i == 0,
            false,
            gists.get(&s.id).map(String::as_str),
            changed_since_read(&reads, s),
        ));
    }
    out
}

/// G16: the digest strip shown above the feed on page 1 for a returning
/// reader. Quiet by design (a labelled compact list, not full cards) with
/// one catch-up action that marks the listed stories seen via `/api/seen`.
pub(crate) fn render_catchup(stories: &[Story], now_ts: i64) -> String {
    if stories.is_empty() {
        return String::new();
    }
    let ids: Vec<String> = stories.iter().map(|s| s.id.to_string()).collect();
    let items: Vec<String> = stories
        .iter()
        .map(|s| {
            let when = relative_time(s.published, now_ts);
            let meta = if when.is_empty() {
                esc(&s.source)
            } else {
                format!("{} · {}", esc(&s.source), esc(&when))
            };
            format!(
                "<li><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a><span class=\"catchup-meta\">{meta}</span></li>",
                id = s.id,
                title = esc(&s.title),
                meta = meta,
            )
        })
        .collect();
    format!(
        "<section class=\"catchup\" aria-label=\"Since you were last here\"><div class=\"catchup-head\"><h2>Since you were last here</h2><button class=\"ghost\" data-action=\"catchup-seen\" data-ids=\"{ids}\">Mark all as seen</button></div><ul class=\"catchup-list\">{items}</ul></section>",
        ids = ids.join(","),
        items = items.join(""),
    )
}

/// Short, stable content hash used to version cached assets: a deploy changes
/// the content, so the URL changes and clients fetch the new asset right away,
/// while repeat loads with the same content hit the browser cache. Not
/// cryptographic - just a cache-buster (FNV-1a).
pub(crate) fn asset_version(content: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in content.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

pub(crate) fn css_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| asset_version(CSS)).as_str()
}

pub(crate) fn js_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| asset_version(JS)).as_str()
}

pub(crate) fn layout_script() -> String {
    // Pre-paint boot JS, served from /assets/boot.js (T32: no inline scripts).
    let entries = config_entries();
    let (theme, layout) = ui_defaults_from(&entries);
    format!(
        "window.__rbConfig={{theme:\"{theme}\",layout:\"{layout}\"}};(function(){{var c=window.__rbConfig||{{}};var t=localStorage.getItem('rainbow-theme')||c.theme||'system';var d=t==='dark'||(t==='system'&&matchMedia('(prefers-color-scheme: dark)').matches);document.documentElement.dataset.theme=d?'dark':'light';var q=new URLSearchParams(location.search).get('layout');if(q==='index'||q==='reading'){{localStorage.setItem('rainbow-layout',q);document.documentElement.dataset.layout=q;}}else{{document.documentElement.dataset.layout=localStorage.getItem('rainbow-layout')||c.layout||'reading';}}}})();"
    )
}

pub(crate) fn page(title: &str, body: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title} · Rainbow</title><link rel="icon" href="data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20viewBox='0%200%2032%2032'%3E%3Crect%20width='32'%20height='32'%20rx='7'%20fill='%2327272a'/%3E%3Crect%20x='8'%20y='10'%20width='16'%20height='4'%20rx='2'%20fill='%23fafafa'/%3E%3Crect%20x='8'%20y='18'%20width='10'%20height='4'%20rx='2'%20fill='%23a1a1aa'/%3E%3C/svg%3E"><link rel="stylesheet" href="/assets/ui.css?v={cssv}"><script src="/assets/boot.js"></script></head><body><a class='skip' href='#main'>Skip to feed</a><header><a class="brand" href="/feed">Rainbow</a><nav aria-label="Main"><a href="/feed">Feed</a><a href="/topics">Topics</a><a href="/saved">Saved</a><a href="/sources">Sources</a><a href="/search">Search</a><a href="/what-changed">Changes</a><a href="/settings">Settings</a><a href="/design">Design</a></nav><div class="controls"><label class="sr" for="layout">Layout</label><select id="layout" aria-label="Layout"><option value="reading">Reading</option><option value="index">Index</option></select><label class="sr" for="theme">Theme</label><select id="theme" aria-label="Theme"><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></div></header><main id="main" tabindex="-1">{body}</main><script src="/assets/ui.js?v={jsv}" defer></script></body></html>"#,
        title = esc(title),
        cssv = css_version(),
        jsv = js_version(),
        body = body
    )
}

/// Days since 1970-01-01 to (year, month, day); inverse of `days_from_civil`.
pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub(crate) const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// G15: UTC day number (days since the epoch) for a timestamp.
pub(crate) fn unix_day(ts: i64) -> i64 {
    ts.div_euclid(86_400)
}

/// G15: the host's current UTC offset in seconds, read once from the
/// system clock (`date +%z`) and cached, so day dividers follow the
/// owner's lived day instead of UTC midnight. Falls back to UTC when the
/// offset cannot be read. The current offset is applied to every
/// timestamp, so a story sitting within an hour of local midnight across
/// a DST change can land on the neighbouring day; retention bounds that
/// window (docs/decisions.md 2026-12-30).
pub(crate) fn local_offset_secs() -> i64 {
    static OFF: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| {
        std::process::Command::new("date")
            .arg("+%z")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map_or(0, |s| parse_z_offset(&s))
    })
}

/// Parse a `date +%z` field like "-0500" or "+0130" into seconds.
pub(crate) fn parse_z_offset(s: &str) -> i64 {
    let s = s.trim();
    let (sign, rest) = if let Some(r) = s.strip_prefix('+') {
        (1, r)
    } else if let Some(r) = s.strip_prefix('-') {
        (-1, r)
    } else {
        return 0;
    };
    // +hhmm (a trailing seconds field is ignored); shorter is malformed.
    if rest.len() < 4 {
        return 0;
    }
    let Some(hh) = rest.get(0..2).and_then(|h| h.parse::<i64>().ok()) else {
        return 0;
    };
    let mm = rest
        .get(2..4)
        .and_then(|m| m.parse::<i64>().ok())
        .unwrap_or(0);
    sign * (hh * 3600 + mm * 60)
}

/// G15: local day number — the day boundary the reader lives by.
pub(crate) fn unix_day_local(ts: i64) -> i64 {
    (ts + local_offset_secs()).div_euclid(86_400)
}

/// G15: weekday name for a UTC day number. 1970-01-01 (day 0) was a
/// Thursday, which is index 4 in a Sunday-first array, hence +4.
pub(crate) fn weekday_name(day: i64) -> &'static str {
    WEEKDAYS[usize::try_from((day + 4).rem_euclid(7)).unwrap_or(0)]
}

/// G15: day divider label relative to the frozen visit day: "Today",
/// "Yesterday", else "Monday, Dec 28" (year added when it differs).
pub(crate) fn day_label(day: i64, ref_day: i64) -> String {
    if day == ref_day {
        return "Today".to_string();
    }
    if day == ref_day - 1 {
        return "Yesterday".to_string();
    }
    let (y, m, d) = civil_from_days(day);
    let mon = MONTHS[usize::try_from((m - 1).clamp(0, 11)).unwrap_or(0)];
    let wd = weekday_name(day);
    if y == civil_from_days(ref_day).0 {
        format!("{wd}, {mon} {d}")
    } else {
        format!("{wd}, {mon} {d}, {y}")
    }
}

/// Quiet human time for cards: relative when recent, a plain date when
/// old. Never invents a date when the source did not give one.
pub(crate) fn relative_time(published: i64, now_ts: i64) -> String {
    if published <= 0 {
        return String::new();
    }
    let diff = now_ts.saturating_sub(published);
    if diff < 60 {
        return "just now".into();
    }
    if diff < 3600 {
        return format!("{}m ago", diff / 60);
    }
    if diff < 86_400 {
        return format!("{}h ago", diff / 3600);
    }
    if diff < 7 * 86_400 {
        return format!("{}d ago", diff / 86_400);
    }
    let (y, m, d) = civil_from_days(unix_day(published));
    let this_year = civil_from_days(unix_day(now_ts)).0;
    let mon = MONTHS[usize::try_from((m - 1).clamp(0, 11)).unwrap_or(0)];
    if y == this_year {
        format!("{mon} {d}")
    } else {
        format!("{mon} {d}, {y}")
    }
}

/// U02: escaped snippet around the first term match. Markup is
/// added only around already-escaped text, so story content can
/// never inject HTML.
pub(crate) fn safe_snippet(text: &str, terms: &[String], radius: usize) -> String {
    let lower = text.to_lowercase();
    let Some(term) = terms.iter().find(|t| lower.contains(t.as_str())) else {
        return esc(&text.chars().take(160).collect::<String>());
    };
    let pos = lower.find(term.as_str()).unwrap_or(0);
    let mut start = 0usize;
    for (i, _) in text.char_indices() {
        if i < pos.saturating_sub(radius) {
            start = i;
        }
    }
    let mut end = text.len();
    for (i, _) in text.char_indices() {
        if i >= pos + term.len() + radius {
            end = i;
            break;
        }
    }
    let window = &text[start..end];
    let Some(raw) = window.to_lowercase().find(term.as_str()) else {
        return esc(window);
    };
    // `raw` is a byte offset into the *lowercased* window. Case-folding can
    // change byte length (ẞ<->ß, İ<->i̇, ß<->ss), so it can land mid-character
    // in the original and panic `split_at`. Clamp to char boundaries: this is
    // byte-identical for ASCII and stays panic-free for any Unicode.
    let mp = window.floor_char_boundary(raw.min(window.len()));
    let mark_end = window.ceil_char_boundary((mp + term.len()).min(window.len()));
    let (pre, mid_rest) = window.split_at(mp);
    let (mid, post) = mid_rest.split_at(mark_end - mp);
    format!("{}<mark>{}</mark>{}", esc(pre), esc(mid), esc(post))
}

/// U01: render stored body as real paragraphs (blank-line split;
/// "# " lines become headings), escaping everything first.
pub(crate) fn paragraphs(body: &str) -> String {
    body.split("\n\n")
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(|b| {
            if let Some(h) = b.strip_prefix("# ") {
                format!("<h2>{}</h2>", esc(&plain_text(h)))
            } else {
                format!("<p>{}</p>", linkify_urls(&esc(&plain_text(b))))
            }
        })
        .collect()
}

/// Compact card: headline, one quiet meta line (source and time only),
/// summary in Reading, and quiet Save/Listen actions. Topic, revision,
/// significance and the Why sentence stay in the story view where they
/// answer a question instead of repeating on every row. When a story has a
/// stored gist for its current revision, that grounded line leads the card
/// (truncated tighter); the publisher's summary is the fallback.
pub(crate) fn card_inner(
    s: &Story,
    now_ts: i64,
    lead: bool,
    saved: bool,
    gist: Option<&str>,
    changed: bool,
) -> String {
    let lede = if let Some(g) = gist.filter(|g| !g.trim().is_empty()) {
        // Sentence-aware: the card shows whole thoughts, not a clipped
        // phrase with an ellipsis (owner feedback 2026-12-30).
        format!("<p class=\"lede\">{}</p>", esc(&truncate_lead(g, 320)))
    } else {
        let summary = truncate_lead(&clean_summary(s), 320);
        if summary.trim().is_empty() {
            String::new()
        } else {
            format!("<p class=\"lede\">{}</p>", esc(&summary))
        }
    };
    let save_btn = if saved {
        format!(
            "<button class=\"ghost\" data-action=\"unsave\" data-id=\"{}\">Remove</button>",
            s.id
        )
    } else {
        format!(
            "<button class=\"ghost\" data-action=\"save\" data-id=\"{}\">Save</button>",
            s.id
        )
    };
    format!(
        "<article class=\"card{lead_cls}\" id=\"story-{id}\" data-action=\"open-sheet\" data-id=\"{id}\"><h2><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a></h2>{meta}{lede}<div class=\"acts\">{save_btn}<button class=\"ghost\" data-action=\"listen\" data-id=\"{id}\">Listen</button><button class=\"ghost\" data-action=\"hide\" data-id=\"{id}\" title=\"Mark as read without opening\">Read</button></div></article>",
        lead_cls = if lead { " lead" } else { "" },
        id = s.id,
        title = esc(&s.title),
        meta = meta_line(s, now_ts, changed),
        lede = lede,
        save_btn = save_btn,
    )
}

/// T31: feed pager with Previous and Next links. `topic` is carried
/// through the links (percent-encoded) so paginating a topic-filtered
/// feed stays in that topic; empty for the unfiltered feed.
pub(crate) fn pager_html(pg: usize, has_next: bool, topic: &str) -> String {
    let base = if topic.is_empty() {
        String::new()
    } else {
        format!("topic={}&", url_encode(topic))
    };
    let mut links = Vec::new();
    if pg > 1 {
        links.push(format!(
            "<a class=\"btn\" href=\"/feed?{base}page={}\">Previous page</a>",
            pg - 1
        ));
    }
    if has_next {
        links.push(format!(
            "<a class=\"btn next\" href=\"/feed?{base}page={}\">Next page</a>",
            pg + 1
        ));
    }
    if links.is_empty() {
        String::new()
    } else {
        format!("<p class=\"pager\">{}</p>", links.join(" "))
    }
}

/// True for URLs safe to render as a clickable external link: only the
/// http(s) schemes, matched case-insensitively. Feed item URLs are
/// publisher-supplied and could carry any scheme (`javascript:`, `data:`,
/// ...); CSP `script-src 'self'` blocks script execution from those, but
/// they have no business being links at all.
pub(crate) fn is_linkable_url(url: &str) -> bool {
    let scheme = url.to_ascii_lowercase();
    scheme.starts_with("http://") || scheme.starts_with("https://")
}

/// The story page's "Open original" control. Only http(s) URLs become a
/// link; the control is omitted for anything else. The stored URL is
/// untouched — it is the story's identity key.
pub(crate) fn open_original_button(url: &str) -> String {
    if is_linkable_url(url) {
        format!(
            "<a class=\"btn primary\" href=\"{}\" target=\"_blank\" rel=\"noopener\">Open original <span aria-hidden=\"true\">↗</span></a>",
            esc(url)
        )
    } else {
        String::new()
    }
}
