//! Presentation seam (G19 step 3, moved verbatim out of main.rs): feed
//! cards, catch-up digest, day markers, relative time and the page shell.

use crate::{
    CSS, EvidencePassage, JS, PAGE_SIZE, STARTER_OPML, Story, WELCOME_PACKS, article_fetch_config,
    background_for, changed_since_read, clean_summary, comparison_for, config_entries,
    dedupe_versions, feature_enabled, feed_order_with, figures_for_story, get_story, gists_for,
    gravity_adjacent, linkify_urls, load_stories_lite, meta_line, now, parse_opml,
    quiet_source_names, read_map, read_next, reading_time, scheduler_config, source_health_detail,
    stored_fig_spec, story_timeline_entries, summary_for, topic_deltas, url_encode,
    weekly_worth_it, what_changed,
};
use rainbow_config::ui_defaults_from;
use rainbow_core::{Figure, MONTHS, SpecFigure, esc, esc_md, plain_text, truncate_lead};
use rainbow_enrich::figures_from;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
use crate::{
    extract_timeline, strip_attr_residue, strip_trailing_publisher_credit,
    strip_trailing_read_more_at,
};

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
    let mut ranked = feed_order_with(load_stories_lite(conn), |t| *deltas.get(t).unwrap_or(&0));
    // T78: the same gravity adjacency pass as the main feed, so a topic
    // page keeps the "same learned order as the feed" promise when
    // feature.gravity is on.
    if feature_enabled(&config_entries(), "gravity") {
        let mut moved = HashMap::new();
        gravity_adjacent(&mut ranked, &mut moved);
    }
    let ordered: Vec<Story> = ranked.into_iter().filter(|s| s.topic == topic).collect();
    let total = ordered.len();
    let ids: Vec<i64> = ordered.iter().map(|s| s.id).collect();
    let gists = gists_for(conn, &ids);
    let reads = read_map(conn);
    let forms = feature_enabled(&config_entries(), "forms");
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
            card_form(s, i == 0 && pg == 1, forms),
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
/// without a published date carry no day and break no chain. `quiet_marker`
/// (T81) swaps the first earlier-day divider after today for the gentler
/// "Earlier than this morning"; the crossing is decided from `prev`, so it
/// fires at most once across an infinite-scroll sequence of pages.
pub(crate) fn render_feed_cards(
    conn: &Connection,
    stories: &[Story],
    now_ts: i64,
    ref_day: i64,
    prev_day: Option<i64>,
    quiet_marker: bool,
) -> String {
    let stories = dedupe_versions(conn, stories.to_vec());
    let ids: Vec<i64> = stories.iter().map(|s| s.id).collect();
    let gists = gists_for(conn, &ids);
    let reads = read_map(conn);
    let forms = feature_enabled(&config_entries(), "forms");
    let mut out = String::new();
    let mut prev = prev_day;
    // T81: the quiet marker fires at most once per rendered sequence. The
    // learned order is significance-first, not day-monotonic, so days step
    // back and forth; only the first crossing out of today gets the gentle
    // label, later crossings keep their bare labels.
    let mut quiet_emitted = false;
    for (i, s) in stories.iter().enumerate() {
        if s.published > 0 {
            let day = unix_day_local(s.published);
            if prev.is_none_or(|p| p != day) {
                let crossing = quiet_marker
                    && !quiet_emitted
                    && day < ref_day
                    && prev.is_some_and(|p| p >= ref_day);
                if crossing {
                    quiet_emitted = true;
                }
                let label = if crossing {
                    "Earlier than this morning".to_string()
                } else {
                    day_label(day, ref_day)
                };
                let _ = std::fmt::Write::write_fmt(
                    &mut out,
                    format_args!("<div class=\"day-marker\">{label}</div>"),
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
            card_form(s, i == 0, forms),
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
                let iso = iso_day(s.published);
                let when_html = if iso.is_empty() {
                    esc(&when)
                } else {
                    format!("<time datetime=\"{iso}\">{}</time>", esc(&when))
                };
                format!("{} · {}", esc(&s.source), when_html)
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

/// Content version of the generated pre-paint boot script. T58/F26: the boot
/// script carries the configured theme/layout defaults, so it is versioned
/// like css/js; the URL changes when the script changes and it can be cached
/// immutably instead of revalidating for five minutes.
pub(crate) fn boot_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| asset_version(&layout_script())).as_str()
}

pub(crate) fn page(title: &str, body: &str) -> String {
    page_with_head(title, body, "")
}

/// T91: the page shell with an extra head fragment. The feed passes the
/// next-page prefetch link here; an empty fragment keeps `page()` output
/// byte-identical to before.
pub(crate) fn page_with_head(title: &str, body: &str, head_extra: &str) -> String {
    // T90/T92/T96: body hooks for opt-in features. rb-cv skips drawing
    // offscreen cards (content-visibility); rb-autohide slides the sticky
    // header away on scroll down; rb-mh lets phone-width headlines wrap
    // naturally instead of balancing. Off, the markup is unchanged.
    let mut body_cls: Vec<&str> = Vec::new();
    if feature_enabled(&config_entries(), "content_visibility") {
        body_cls.push("rb-cv");
    }
    if feature_enabled(&config_entries(), "header_autohide") {
        body_cls.push("rb-autohide");
    }
    if feature_enabled(&config_entries(), "mobile_headlines") {
        body_cls.push("rb-mh");
    }
    let cv = if body_cls.is_empty() {
        String::new()
    } else {
        format!(r#" class="{}""#, body_cls.join(" "))
    };
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title} · Rainbow</title><link rel="icon" href="data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20viewBox='0%200%2032%2032'%3E%3Crect%20width='32'%20height='32'%20rx='7'%20fill='%2327272a'/%3E%3Crect%20x='8'%20y='10'%20width='16'%20height='4'%20rx='2'%20fill='%23fafafa'/%3E%3Crect%20x='8'%20y='18'%20width='10'%20height='4'%20rx='2'%20fill='%23a1a1aa'/%3E%3C/svg%3E"><link rel="stylesheet" href="/assets/ui.css?v={cssv}"><script src="/assets/boot.js?v={bootv}"></script>{head_extra}</head><body{cv}><a class='skip' href='#main'>Skip to feed</a><header><a class="brand" href="/feed">Rainbow</a><nav aria-label="Main"><a href="/feed">Feed</a><a href="/topics">Topics</a><a href="/saved">Saved</a><a href="/sources">Sources</a><a href="/search">Search</a><a href="/what-changed">Changes</a><a href="/settings">Settings</a><a href="/design">Design</a></nav><div class="controls"><label class="sr" for="layout">Layout</label><select id="layout" aria-label="Layout"><option value="reading">Reading</option><option value="index">Index</option></select><label class="sr" for="theme">Theme</label><select id="theme" aria-label="Theme"><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></div></header><main id="main" tabindex="-1">{body}</main><script src="/assets/ui.js?v={jsv}" defer></script></body></html>"#,
        title = esc(title),
        head_extra = head_extra,
        cv = cv,
        cssv = css_version(),
        jsv = js_version(),
        bootv = boot_version(),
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
    // T56/F24: the plain-date branch uses the LOCAL day for both the
    // published date and "this year", so the visible date agrees with the
    // <time datetime> (also local) and the day dividers near midnight.
    let (y, m, d) = civil_from_days(unix_day_local(published));
    let this_year = civil_from_days(unix_day_local(now_ts)).0;
    let mon = MONTHS[usize::try_from((m - 1).clamp(0, 11)).unwrap_or(0)];
    if y == this_year {
        format!("{mon} {d}")
    } else {
        format!("{mon} {d}, {y}")
    }
}

/// Machine-readable date for `<time datetime>`: the published timestamp's
/// LOCAL calendar day as YYYY-MM-DD. T56/F24: this is the same day the
/// feed's day dividers use (`unix_day_local`), so the machine-readable
/// date matches the reader's lived day instead of drifting a day off UTC
/// midnight. Empty for a non-positive timestamp, so callers fall back to a
/// plain span.
pub(crate) fn iso_day(ts: i64) -> String {
    iso_day_offset(ts, local_offset_secs())
}

/// T56/F24: the pure core of `iso_day` at a fixed UTC offset, so tests can
/// pin the local-day behaviour without depending on the host timezone.
/// `iso_day` is this with the host's `local_offset_secs()`.
pub(crate) fn iso_day_offset(ts: i64, offset_secs: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let (y, m, d) = civil_from_days(unix_day(ts + offset_secs));
    format!("{y:04}-{m:02}-{d:02}")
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

/// T79: the feed form of a card, deterministic from stored fields only
/// (task card T79). Lead wins at i == 0; a thin, low-significance story
/// is a Brief (headline + meta + actions, no lede); a story whose
/// reading time reaches 8 minutes is a Long read (a quiet "N min" meta
/// item); everything else is Standard. With `forms` off (the default)
/// this is None: no data-form attribute and the rendering stays
/// byte-identical to the pre-forms feed. Picture/Conversation/Plate/Figure
/// forms stay skipped: they need automatic licensed media or structured
/// figures (T85).
pub(crate) fn card_form(s: &Story, lead: bool, forms: bool) -> Option<&'static str> {
    if !forms {
        return None;
    }
    if lead {
        return Some("lead");
    }
    if s.body.chars().count() < 160 && s.significance < 20 {
        return Some("brief");
    }
    if reading_time(&s.body).is_some_and(|m| m >= 8) {
        return Some("long");
    }
    Some("standard")
}

/// T80: the two-picture rhythm rule, as a pure server-side helper for when
/// licensed media exists (picture licensing is manual today, so this is a
/// tested helper, not yet wired into the live feed). Given a left-to-right
/// sequence of "this card carries a licensed picture" flags, no more than
/// two consecutive pictures may stand: the pass demotes the third and any
/// later consecutive picture to a plain card, then restarts the run, so a
/// stack of pictures settles into a picture-picture-break rhythm.
/// Deterministic, allocation-free, and it only ever turns true into false
/// (a plain card is never promoted to a picture).
#[allow(dead_code)] // dormant until licensed media lands; kept tested on purpose
pub(crate) fn picture_rhythm(has_picture: &mut [bool]) {
    let mut run = 0usize;
    for flag in has_picture.iter_mut() {
        if *flag {
            run += 1;
            if run > 2 {
                *flag = false;
                run = 0;
            }
        } else {
            run = 0;
        }
    }
}

/// Compact card: headline, one quiet meta line (source and time only),
/// summary in Reading, and quiet Save/Listen actions. Topic, revision,
/// significance and the Why sentence stay in the story view where they
/// answer a question instead of repeating on every row. When a story has a
/// stored gist for its current revision, that grounded line leads the card
/// (truncated tighter); the publisher's summary is the fallback. `form`
/// comes from `card_form` and drives the T79 data-form attribute, the
/// Brief lede suppression and the Long reading pace.
pub(crate) fn card_inner(
    s: &Story,
    now_ts: i64,
    lead: bool,
    saved: bool,
    gist: Option<&str>,
    changed: bool,
    form: Option<&'static str>,
) -> String {
    // T79: a Brief carries headline + meta + actions, no lede.
    let lede = if form == Some("brief") {
        String::new()
    } else if let Some(g) = gist.filter(|g| !g.trim().is_empty()) {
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
    // T79: a Long read carries the quiet "N min" meta item.
    let reading_min = if form == Some("long") {
        reading_time(&s.body)
    } else {
        None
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
        "<article class=\"card{lead_cls}\" id=\"story-{id}\"{data_form} data-action=\"open-sheet\" data-id=\"{id}\"><h2><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a></h2>{meta}{lede}<div class=\"acts\">{save_btn}<button class=\"ghost\" data-action=\"listen\" data-id=\"{id}\">Listen</button><button class=\"ghost\" data-action=\"hide\" data-id=\"{id}\" title=\"Mark as read without opening\">Read</button></div></article>",
        lead_cls = if lead { " lead" } else { "" },
        id = s.id,
        data_form = form.map_or_else(String::new, |f| format!(" data-form=\"{f}\"")),
        title = esc(&s.title),
        meta = meta_line(s, now_ts, changed, reading_min),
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

/// F5: the compact "Background from your feed" section. Renders when at
/// least two background stories exist (one link is a footnote, not a
/// section); otherwise nothing.
pub(crate) fn background_html(conn: &Connection, s: &Story, same: &HashSet<String>) -> String {
    use std::fmt::Write as _;
    let bg = background_for(conn, s, same);
    if bg.len() < 2 {
        return String::new();
    }
    let mut items = String::new();
    for o in &bg {
        let ago = relative_time(o.published, now());
        let iso = iso_day(o.published);
        let ago_html = if iso.is_empty() {
            esc(&ago)
        } else {
            format!("<time datetime=\"{iso}\">{}</time>", esc(&ago))
        };
        let _ = write!(
            items,
            "<li><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a><span class=\"src\">{source} · {ago}</span></li>",
            id = o.id,
            title = esc(&o.title),
            source = esc(&o.source),
            ago = ago_html
        );
    }
    format!(
        "<section class=\"panel background\"><h2>Background from your feed</h2><ul class=\"others\">{items}</ul></section>"
    )
}

/// S03: the "How coverage differs" panel, rendered under "Other sources".
/// A stored comparison for the current revision renders with its passages;
/// related versions that are all wire copies say so and stop (no
/// manufactured balance); an eligible cluster with no comparison yet, or
/// no related versions at all, renders nothing (grounded or absent).
pub(crate) fn comparison_html(conn: &Connection, s: &Story, rel: &[Story]) -> String {
    use std::fmt::Write as _;
    if rel.is_empty() {
        return String::new();
    }
    if let Some(cmp) = comparison_for(conn, s.id, s.revision) {
        let body = cmp["body"].as_str().unwrap_or("").trim();
        if body.is_empty() {
            return String::new();
        }
        let model = cmp["model"].as_str().unwrap_or("");
        // Owner feedback 2026-12-30: same small-badge attribution as the
        // gist panel; the full sentence lives in the title tooltip.
        let badge = if model == "extractive" {
            "<span class=\"badge\" title=\"Selected from each source's stored text by code, not a model.\">code</span>".to_string()
        } else {
            format!(
                "<span class=\"badge\" title=\"Generated by the local model ({}) from the stored texts of these sources; numbers and quotes were checked against them.\">LLM</span>",
                esc(model)
            )
        };
        let mut lines = String::new();
        for line in body.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let _ = write!(lines, "<li>{}</li>", esc_md(line));
        }
        let mut cites = String::new();
        if let Some(arr) = cmp["citations"].as_array() {
            for c in arr {
                let Some(excerpt) = c["excerpt"].as_str() else {
                    continue;
                };
                if excerpt.trim().is_empty() {
                    continue;
                }
                let cid = c["story_id"].as_i64().unwrap_or(0);
                let _ = write!(
                    cites,
                    "<li><blockquote><a href=\"/story/{cid}\">{excerpt}</a></blockquote></li>",
                    cid = cid,
                    excerpt = esc(excerpt)
                );
            }
        }
        // F3: same quiet treatment as the gist panel; the excerpts point
        // at the other stories in the cluster, which are linked under
        // "Other sources" anyway.
        let cites_html = if cites.is_empty() {
            String::new()
        } else {
            format!(
                "<p class=\"checked-line\">Checked against the sources' stored text. <details class=\"cites cites-quiet\"><summary>show passages</summary><ul>{cites}</ul></details></p>"
            )
        };
        return format!(
            "<section class=\"panel comparison\"><h2>How coverage differs {badge}</h2><ul class=\"cmp-lines\">{lines}</ul>{cites_html}</section>"
        );
    }
    if rel.iter().all(|o| o.independent != 1) {
        return "<section class=\"panel comparison\"><h2>How coverage differs</h2><p class=\"note\">Every stored version of this event traces to one origin, so there is no comparison to make. It is counted once, not as independent coverage.</p></section>".to_string();
    }
    String::new()
}

pub(crate) fn diary_html(conn: &Connection) -> String {
    let rows: Vec<String> = match conn
        .prepare("SELECT id,version,kind,topic,text,undone FROM diary ORDER BY id DESC LIMIT 50")
    {
        Ok(mut st) => st
            .query_map([], |r| {
                let kind: String = r.get(2)?;
                let undone: i64 = r.get(5)?;
                let id: i64 = r.get(0)?;
                let undo = if kind == "preference" && undone == 0 {
                    format!(" <button class=\"ghost\" data-action=\"undo-diary\" data-id=\"{id}\">Undo</button>")
                } else {
                    String::new()
                };
                Ok(format!(
                    "<li><strong>#{} v{}</strong> {} {} {} {}{}",
                    id,
                    r.get::<_, i64>(1)?,
                    esc(&kind),
                    esc(&r.get::<_, String>(3)?),
                    esc(&r.get::<_, String>(4)?),
                    if undone != 0 { "(undone)" } else { "" },
                    undo
                ))
            })
            .map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    if rows.is_empty() {
        return "<div class=\"page-head\"><h1 class=\"page-title\">What changed</h1></div><p class=\"empty\">No diary entries yet. Preferences and learned changes will appear here, with undo available from the command line.</p>".into();
    }
    format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">What changed</h1><p>Every preference and learned change, newest first.</p></div><p class=\"note\">Undo: <code>rainbow diary undo &lt;id&gt;</code></p><ul class=\"diary\">{}</ul>",
        rows.join("")
    )
}

/// Figures shown on the page/sheet: with `feature.charts` on and a
/// non-empty current-revision spec, code-drawn inline SVG charts replace
/// the typed sentences; otherwise the extraction stays pure, while any
/// figure whose sentence is already visible in the story timeline is
/// dropped there so the reader never sees the same sentence twice.
pub(crate) fn figures_html_for_story(conn: &Connection, s: &Story) -> String {
    // T85: draw from the validated spec rows when the charts flag is on.
    // An empty/absent spec falls through to the typed-sentence fallback.
    if feature_enabled(&config_entries(), "charts")
        && let Some(spec) = stored_fig_spec(conn, s.id, s.revision)
    {
        let charts = charts_from_spec(&spec);
        if !charts.is_empty() {
            return charts;
        }
    }
    let timeline = story_timeline_entries(s);
    let figures = figures_for_story(conn, s);
    let kept: Vec<Figure> = figures
        .into_iter()
        .filter(|f| {
            let sentence = f.sentence.trim();
            !timeline.iter().any(|t| t.trim() == sentence)
        })
        .collect();
    figures_from(&kept)
}

/// T85: render validated chart spec rows as small inline SVGs built only
/// from code-drawn paths. Bars start at zero and are labelled directly;
/// the unit and source are stated and a screen-reader text version lists
/// every value and source sentence, so no meaning is trapped in the
/// graphic. Rows with an empty sentence cannot trace to a validated
/// sentence and are never drawn. Returns empty when nothing is drawable,
/// so the caller keeps the typed-sentence fallback.
pub(crate) fn charts_from_spec(spec: &[SpecFigure]) -> String {
    let grounded: Vec<&SpecFigure> = spec
        .iter()
        .filter(|r| !r.sentence.trim().is_empty())
        .collect();
    let bars: Vec<&SpecFigure> = grounded
        .iter()
        .copied()
        .filter(|r| r.kind == "bars")
        .take(4)
        .collect();
    let timeline: Vec<&SpecFigure> = grounded
        .iter()
        .copied()
        .filter(|r| r.kind == "timeline")
        .take(5)
        .collect();
    let mut out = String::new();
    if !bars.is_empty() {
        out.push_str(&bars_chart_svg(&bars));
    }
    if !timeline.is_empty() {
        out.push_str(&timeline_chart_svg(&timeline));
    }
    out
}

/// T85: the first number in a value string (commas and one decimal point
/// allowed), for proportional bar widths. Unparseable values yield 0 and
/// draw a minimal stub bar; the exact value still appears as text.
fn chart_number(value: &str) -> f64 {
    let mut num = String::new();
    let mut seen = false;
    for c in value.chars() {
        if c.is_ascii_digit() {
            num.push(c);
            seen = true;
        } else if c == '.' && seen && !num.contains('.') {
            num.push(c);
        } else if seen {
            break;
        }
    }
    num.parse().unwrap_or(0.0)
}

/// T85: keep a label short enough to sit beside its bar without overflow.
fn chart_truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('\u{2026}');
        t
    }
}

/// T85: the screen-reader text version — every value, unit and source
/// sentence, so the chart is never only a picture.
fn chart_text_version(rows: &[&SpecFigure]) -> String {
    rows.iter()
        .map(|r| {
            let unit = if r.unit.is_empty() {
                String::new()
            } else {
                format!(" {}", r.unit)
            };
            format!("{}: {}{}. {}", r.label, r.value, unit, r.sentence)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// T85: horizontal bar chart. One accent colour (no hue coding), bars
/// start at the zero baseline on the left, each labelled directly, with
/// the value and unit at the bar end. Row counts are tiny and bounded, so
/// the usize→f64 casts for geometry are lossless in practice.
#[allow(clippy::cast_precision_loss)]
fn bars_chart_svg(bars: &[&SpecFigure]) -> String {
    use std::fmt::Write as _;
    let unit = bars
        .iter()
        .map(|b| b.unit.as_str())
        .find(|u| !u.is_empty())
        .unwrap_or("");
    let row_h = 34.0;
    let label_w = 110.0;
    let plot_w = 170.0;
    let height = row_h * bars.len() as f64 + 16.0;
    let vals: Vec<f64> = bars.iter().map(|b| chart_number(&b.value)).collect();
    let max = vals.iter().copied().fold(0.0f64, f64::max).max(1.0);
    let aria = bars
        .iter()
        .map(|b| format!("{} {}", b.label, b.value))
        .collect::<Vec<_>>()
        .join(", ");
    let mut svg = String::new();
    let _ = write!(
        svg,
        "<svg role=\"img\" aria-label=\"Bar chart: {}\" viewBox=\"0 0 400 {:.0}\" width=\"400\" height=\"{:.0}\" xmlns=\"http://www.w3.org/2000/svg\">",
        esc(&aria),
        height,
        height
    );
    // Zero baseline: every bar starts here.
    let _ = write!(
        svg,
        "<line x1=\"{label_w:.0}\" y1=\"6\" x2=\"{label_w:.0}\" y2=\"{:.0}\" stroke=\"var(--line)\" stroke-width=\"1\"/>",
        height - 10.0
    );
    for (i, b) in bars.iter().enumerate() {
        let y = 8.0 + i as f64 * row_h;
        let w = ((vals[i] / max) * plot_w).max(2.0);
        let _ = write!(
            svg,
            "<text x=\"0\" y=\"{:.0}\" class=\"chart-label\">{}</text>",
            y + 15.0,
            esc(&chart_truncate(&b.label, 20))
        );
        let _ = write!(
            svg,
            "<rect x=\"{label_w:.0}\" y=\"{y:.0}\" width=\"{w:.1}\" height=\"20\" rx=\"2\" fill=\"var(--accent)\"/>",
        );
        let unit_txt = if b.unit.is_empty() {
            String::new()
        } else {
            format!(" {}", esc(&b.unit))
        };
        let _ = write!(
            svg,
            "<text x=\"{:.1}\" y=\"{:.0}\" class=\"chart-value\">{}{}</text>",
            label_w + w + 6.0,
            y + 15.0,
            esc(&b.value),
            unit_txt
        );
    }
    svg.push_str("</svg>");
    format!(
        "<figure class=\"chart\" data-chart=\"bars\">{svg}<figcaption class=\"chart-caption\"><span class=\"chart-unit\">{}</span><span class=\"sr\">{}</span></figcaption></figure>",
        if unit.is_empty() {
            String::new()
        } else {
            format!("Unit: {}.", esc(unit))
        },
        esc(&chart_text_version(bars))
    )
}

/// T85: dated timeline. A vertical spine with one dot per entry, the date
/// and label drawn directly beside it, in the same single accent colour.
/// Row counts are tiny and bounded, so the usize→f64 casts are lossless.
#[allow(clippy::cast_precision_loss)]
fn timeline_chart_svg(rows: &[&SpecFigure]) -> String {
    use std::fmt::Write as _;
    let row_h = 44.0;
    let height = row_h * rows.len() as f64 + 12.0;
    let aria = rows
        .iter()
        .map(|r| format!("{} {}", r.value, r.label))
        .collect::<Vec<_>>()
        .join(", ");
    let mut svg = String::new();
    let _ = write!(
        svg,
        "<svg role=\"img\" aria-label=\"Timeline: {}\" viewBox=\"0 0 400 {:.0}\" width=\"400\" height=\"{:.0}\" xmlns=\"http://www.w3.org/2000/svg\">",
        esc(&aria),
        height,
        height
    );
    // Vertical spine the dots sit on.
    let _ = write!(
        svg,
        "<line x1=\"10\" y1=\"8\" x2=\"10\" y2=\"{:.0}\" stroke=\"var(--line)\" stroke-width=\"1\"/>",
        height - 4.0
    );
    for (i, r) in rows.iter().enumerate() {
        let y = 16.0 + i as f64 * row_h;
        let _ = write!(
            svg,
            "<circle cx=\"10\" cy=\"{y:.0}\" r=\"4\" fill=\"var(--accent)\"/>",
        );
        let _ = write!(
            svg,
            "<text x=\"26\" y=\"{:.0}\" class=\"chart-date\">{}</text>",
            y - 2.0,
            esc(&chart_truncate(&r.value, 24))
        );
        let _ = write!(
            svg,
            "<text x=\"26\" y=\"{:.0}\" class=\"chart-tl-label\">{}</text>",
            y + 15.0,
            esc(&chart_truncate(&r.label, 40))
        );
    }
    svg.push_str("</svg>");
    format!(
        "<figure class=\"chart\" data-chart=\"timeline\">{svg}<figcaption class=\"chart-caption\"><span class=\"sr\">{}</span></figcaption></figure>",
        esc(&chart_text_version(rows))
    )
}

/// S02: the "The gist" panel — a grounded generated summary; the quiet
/// line and small disclosure (F3) keep the grounding signal, citations
/// stay stored for audit. Empty when the story's current revision has no
/// gist (never fabricate, never promise).
/// Renders the gist panel, or nothing when no summary is stored for the
/// current revision. `voices` (T82) tags the generated body with
/// `data-voice="system"` so clients can tell it from publisher text.
pub(crate) fn gist_html(conn: &Connection, s: &Story, voices: bool) -> String {
    use std::fmt::Write as _;
    let Some(sum) = summary_for(conn, s.id, s.revision) else {
        return String::new();
    };
    let body = sum["body"].as_str().unwrap_or("").trim();
    if body.is_empty() {
        return String::new();
    }
    let model = sum["model"].as_str().unwrap_or("");
    // Owner feedback 2026-12-30: attribution is a small badge beside the
    // heading, not a full note line; the honest sentence lives in the
    // title tooltip so nothing is overstated and nothing eats space.
    let badge = if model == "extractive" {
        "<span class=\"badge\" title=\"Selected from the stored text by code, not a model.\">code</span>".to_string()
    } else {
        format!(
            "<span class=\"badge\" title=\"Generated by the local model ({}) from the stored text; numbers and quotes were checked against it.\">LLM</span>",
            esc(model)
        )
    };
    let mut cites = String::new();
    if let Some(arr) = sum["citations"].as_array() {
        let linkable = is_linkable_url(&s.url);
        for c in arr {
            let Some(excerpt) = c["excerpt"].as_str() else {
                continue;
            };
            if excerpt.trim().is_empty() {
                continue;
            }
            // Only http(s) story URLs become links; anything else stays an
            // unlinked quote (is_linkable_url).
            let inner = if linkable {
                format!(
                    "<a href=\"{url}\" target=\"_blank\" rel=\"noopener\">{excerpt}</a>",
                    url = esc(&s.url),
                    excerpt = esc(excerpt)
                )
            } else {
                esc(excerpt)
            };
            let _ = write!(cites, "<li><blockquote>{inner}</blockquote></li>");
        }
    }
    // F3: the aggregate "Passages it rests on" list confused readers —
    // on the story page the article it quotes is right below the panel.
    // The quiet line keeps the grounding signal; the small inline
    // disclosure keeps the audit trail for anyone who wants it.
    // Citations stay stored either way (audit).
    let cites_html = if cites.is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"checked-line\">Checked against the original text. <details class=\"cites cites-quiet\"><summary>show passages</summary><ul>{cites}</ul></details></p>"
        )
    };
    // F2: the grounded model timeline renders in the gist panel above the
    // summary prose. Empty (or a NONE verdict) renders nothing; the
    // extractive timeline on the story page is suppressed whenever a
    // model summary exists (see story_timeline).
    let mut timeline_html = String::new();
    if let Some(arr) = sum["timeline"].as_array() {
        let items: Vec<String> = arr
            .iter()
            .filter_map(|e| e.as_str())
            .map(|e| format!("<li>{}</li>", esc(e)))
            .collect();
        if !items.is_empty() {
            timeline_html = format!(
                "<h3>Timeline</h3><ul class=\"timeline\">{}</ul>",
                items.join("")
            );
        }
    }
    format!(
        "<section class=\"panel gist\"><h2>The gist {badge}</h2>{timeline_html}<p class=\"gist-body\"{dv}>{body}</p>{cites_html}</section>",
        body = esc_md(body),
        // T82/T83: the gist is generated text, so with the voices flag on
        // it carries data-voice="system" (sans); with the flag off the
        // markup is unchanged.
        dv = if voices { " data-voice=\"system\"" } else { "" }
    )
}

pub(crate) fn preferences_html(conn: &Connection) -> String {
    let rows: Vec<String> = match conn
        .prepare("SELECT topic,weight FROM preferences ORDER BY topic")
    {
        Ok(mut st) => st
            .query_map([], |r| {
                let topic: String = r.get(0)?;
                let weight: i64 = r.get(1)?;
                Ok(format!(
                    "<li class=\"src-row\"><div class=\"src-main\"><strong>{topic}</strong><span class=\"src-url\">weight {weight} (range -5 to 5)</span></div><div class=\"src-meta\"><button class=\"ghost\" data-action=\"remove-preference\" data-topic=\"{topic_attr}\">Remove</button></div></li>",
                    topic = esc(&topic),
                    topic_attr = esc(&topic),
                    weight = weight
                ))
            })
            .map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    let mut options = String::new();
    for w in -5..=5 {
        let _ = std::fmt::Write::write_fmt(
            &mut options,
            format_args!(
                "<option value=\"{w}\"{}>{w}</option>",
                if w == 0 { " selected" } else { "" }
            ),
        );
    }
    format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">Preferences</h1><p>Explicit topic weights dominate learned nudges</p></div><div class=\"panel panel-flush\"><h2>Set a topic weight</h2><form class=\"inline-form\" data-action=\"add-preference\"><input id=\"pref-topic\" placeholder=\"Topic (e.g. world)\" aria-label=\"Topic\" maxlength=\"200\" required><select id=\"pref-weight\" aria-label=\"Weight\">{options}</select><button>Save weight</button></form><p class=\"note\">Every change and removal is recorded on <a href=\"/what-changed\">What changed</a>. Learned nudges from feedback can be reset without losing explicit weights: <button class=\"ghost\" data-action=\"reset-learning\">Reset learned state</button></p></div><ul class=\"sources-list\">{rows}</ul>{worth}",
        rows = if rows.is_empty() {
            "<li class=\"empty\">No explicit preferences yet.</li>".to_string()
        } else {
            rows.join("")
        },
        worth = worth_it_html(conn, now())
    )
}

/// F6: the compact "Quotes" block. Renders only when the stored text
/// carries strong verbatim quotes; attribution is the source name. The
/// offsets travel in the API payload so a client can re-verify each
/// quote against the stored text.
pub(crate) fn quotes_html_for(quotes: &[EvidencePassage], source: &str) -> String {
    use std::fmt::Write as _;
    if quotes.is_empty() {
        return String::new();
    }
    let mut items = String::new();
    for q in quotes {
        let _ = write!(
            items,
            "<li><blockquote>{text}</blockquote><span class=\"src\">{source}</span></li>",
            text = esc(q.excerpt.trim()),
            source = esc(source)
        );
    }
    format!(
        "<section class=\"panel quotes\"><h2>Quotes</h2><ul class=\"quotes-list\">{items}</ul></section>"
    )
}

pub(crate) fn read_next_html(conn: &Connection, s: &Story) -> String {
    let Some(next) = read_next(conn, s) else {
        return String::new();
    };
    format!(
        "<p class=\"note read-next\">Read next: <a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a></p>",
        id = next.id,
        title = esc(&next.title)
    )
}

/// G6: the related list is computed once per request by the caller and
/// shared by every panel, so the lite scan runs a single time.
pub(crate) fn related_html(rel: &[Story]) -> String {
    use std::fmt::Write as _;
    if rel.is_empty() {
        return String::new();
    }
    let mut items = String::new();
    for o in rel {
        let _ = write!(
            items,
            "<li><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a><span class=\"src\">{source} · revision {rev}{corr}</span></li>",
            id = o.id,
            title = esc(&o.title),
            source = esc(&o.source),
            rev = o.revision,
            corr = if o.corrected { " · corrected" } else { "" }
        );
    }
    format!(
        "<section class=\"panel\"><h2>Other sources</h2><ul class=\"others\">{items}</ul></section>"
    )
}

pub(crate) fn settings_html() -> String {
    let entries = config_entries();
    let (theme, layout) = ui_defaults_from(&entries);
    let (sched_on, iv, rf) = scheduler_config(&entries);
    let (enabled, max_articles) = article_fetch_config(&entries);
    format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">Settings</h1><p>Everything is local and editable</p></div><ul class=\"sources-list\"><li class=\"src-row\"><div class=\"src-main\"><strong>Appearance</strong><span class=\"src-url\">Default theme {theme}, layout {layout}. Switch anytime in the top bar; changes are stored in this browser.</span></div></li><li class=\"src-row\"><div class=\"src-main\"><strong>Sources</strong><span class=\"src-url\">Choose feeds, see health, add by URL, import or export OPML.</span></div><div class=\"src-meta\"><a class=\"btn\" href=\"/sources\">Open sources</a></div></li><li class=\"src-row\"><div class=\"src-main\"><strong>Preferences</strong><span class=\"src-url\">Topic weights and the diary of changes.</span></div><div class=\"src-meta\"><a class=\"btn\" href=\"/preferences\">Open preferences</a></div></li><li class=\"src-row\"><div class=\"src-main\"><strong>Reading memory</strong><span class=\"src-url\">Stories you open are remembered locally so fresh heads do not repeat them.</span></div><div class=\"src-meta\"><button class=\"ghost\" data-action=\"reset-reading\">Reset reading history</button></div></li><li class=\"src-row\"><div class=\"src-main\"><strong>Scheduler</strong><span class=\"src-url\">Ingest every {iv} seconds ({mode}); fresh head {fresh}.</span></div></li><li class=\"src-row\"><div class=\"src-main\"><strong>Article fetch</strong><span class=\"src-url\">Opt-in full text: {articles}.</span></div></li><li class=\"src-row\"><div class=\"src-main\"><strong>Phone pairing</strong><span class=\"src-url\">Enter a 15-minute pairing code to allow LAN media on this browser for 30 days.</span></div><div class=\"src-meta\"><a class=\"btn\" href=\"/pair\">Pair device</a></div></li>\
<li class=\"src-row\"><div class=\"src-main\"><strong>Design study</strong><span class=\"src-url\">Compare the three interface directions.</span></div><div class=\"src-meta\"><a class=\"btn\" href=\"/design\">Open design study</a></div></li><li class=\"src-row\"><div class=\"src-main\"><strong>What changed</strong><span class=\"src-url\">Diary of preferences, feedback and learned changes.</span></div><div class=\"src-meta\"><a class=\"btn\" href=\"/what-changed\">Open diary</a></div></li></ul>",
        iv = iv,
        fresh = if rf == 0 {
            "recomposes on each clean reload".to_string()
        } else {
            format!("window {rf} seconds")
        },
        mode = if sched_on { "on" } else { "off" },
        articles = if enabled {
            format!("on, up to {max_articles} per ingest")
        } else {
            "off".to_string()
        }
    )
}

pub(crate) fn sources_html(conn: &Connection) -> String {
    let now_ts = now();
    let quiet = quiet_source_names(conn, now_ts);
    let rows: Vec<String> = match conn.prepare(
        "SELECT id,name,url,topic,enabled,last_status,last_checked,fail_count,next_retry,note FROM sources ORDER BY enabled DESC, name",
    ) {
        Ok(mut st) => st
            .query_map([], |r| {
                let id: i64 = r.get(0)?;
                let name: String = r.get(1)?;
                let url: String = r.get(2)?;
                let topic: String = r.get(3)?;
                let enabled: i64 = r.get(4)?;
                let status: String = r.get::<usize, String>(5).unwrap_or_default();
                let checked: i64 = r.get::<usize, i64>(6).unwrap_or(0);
                let fails: i64 = r.get::<usize, i64>(7).unwrap_or(0);
                let retry_at: i64 = r.get::<usize, i64>(8).unwrap_or(0);
                // H1: last recorded feed anomaly, cleared on a clean fetch.
                let note: String = r.get::<usize, String>(9).unwrap_or_default();
                // G24: show the last error reason, not just a status word.
                let (state, title) = if enabled == 0 {
                    ("disabled", String::new())
                } else if status == "ok" {
                    ("ok", "Last check".to_string())
                } else if status == "not-modified" {
                    ("not modified", "Last check".to_string())
                } else if status.is_empty() || status == "0" {
                    ("not checked yet", String::new())
                } else if let Some(reason) = status.strip_prefix("error:") {
                    // T65: truncate on a char boundary, not a byte offset —
                    // the old `&reason[..90]` panicked when a multi-byte
                    // character straddled byte 90. Matches the chars().take()
                    // pattern used elsewhere (e.g. the feed lede).
                    let reason = reason.trim();
                    let title = if reason.chars().count() > 90 {
                        format!("{}…", reason.chars().take(90).collect::<String>())
                    } else {
                        reason.to_string()
                    };
                    (reason, title)
                } else {
                    (status.as_str(), status.clone())
                };
                let when = if checked > 0 {
                    relative_time(checked, now_ts)
                } else {
                    String::new()
                };
                let detail = source_health_detail(
                    fails,
                    retry_at,
                    &when,
                    enabled != 0 && quiet.contains(&name),
                    now_ts,
                );
                let detail = if note.is_empty() {
                    detail
                } else {
                    format!("{detail} · {note}")
                };
                let retry_btn = if enabled != 0 && (fails > 0 || retry_at > 0) {
                    format!(
                        "<button class=\"ghost\" data-action=\"retry-source\" data-id=\"{id}\">Retry now</button>"
                    )
                } else {
                    String::new()
                };
                Ok(format!(
                    "<li class=\"src-row\"><div class=\"src-main\"><strong>{name}</strong><span class=\"src-url\">{url}</span></div><div class=\"src-meta\"><span class=\"tag\">{topic}</span><span class=\"health{ok}\" title=\"{title}\">{state}{detail}</span>{retry_btn}<button class=\"ghost\" data-action=\"toggle-source\" data-id=\"{id}\">{toggle}</button><button class=\"ghost danger\" data-action=\"delete-source\" data-id=\"{id}\">Remove</button></div></li>",
                    name = esc(&name),
                    url = esc(&url),
                    topic = esc(&topic),
                    ok = if state == "ok" || state == "not modified" { " ok" } else { " warn" },
                    state = esc(state),
                    title = esc(&title),
                    retry_btn = retry_btn,
                    id = id,
                    toggle = if enabled == 0 { "Enable" } else { "Disable" },
                ))
            })
            .map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    let count = rows.len();
    format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">Sources</h1><p>{count} configured</p></div><div class=\"panel panel-flush\"><h2>Add a source</h2><form class=\"inline-form\" data-action=\"add-source\"><input id=\"src-name\" placeholder=\"Name\" aria-label=\"Source name\" required><input id=\"src-url\" placeholder=\"https://example.com/feed.xml\" aria-label=\"Feed URL\" required><input id=\"src-topic\" placeholder=\"Topic (world)\" aria-label=\"Topic\"><button>Add source</button><button class=\"btn ghost\" type=\"button\" data-action=\"discover-feeds\">Find feeds</button></form><p class=\"note\">Feeds are checked before saving: only public http(s) URLs are accepted. Paste a site URL and press Find feeds to see the feeds it declares.</p><div id=\"discover-out\" role=\"status\"></div></div><ul class=\"sources-list\">{rows}</ul><div class=\"pager\"><a class=\"btn\" href=\"/sources/export\">Export OPML</a><label class=\"btn\">Import OPML<input type=\"file\" id=\"opml-file\" accept=\".opml,.xml,text/xml\" hidden data-action=\"import-opml\"></label></div>",
        rows = if rows.is_empty() {
            "<li class=\"empty\">No sources yet. Add one above or import an OPML file.</li>"
                .to_string()
        } else {
            rows.join("")
        }
    )
}

#[cfg(test)]
pub(crate) fn timeline_html(text: &str) -> String {
    // Clean HTML attribute residue first so a dated sentence carrying junk
    // (data-...="...") does not render the raw attributes, then drop
    // trailing feed boilerplate so a credit sentence's year ("...Watch in
    // 2027 appeared first on ...") is not mined as a timeline entry.
    let cleaned =
        strip_trailing_publisher_credit(&strip_trailing_read_more_at(&strip_attr_residue(text)));
    timeline_list_html(&extract_timeline(&cleaned))
}

pub(crate) fn timeline_list_html(entries: &[String]) -> String {
    // One stray date (a year on a book list, an opinion aside) is noise, not
    // a timeline. Show a timeline only when at least two distinct dated
    // sentences make an actual sequence (owner feedback 2026-12-30).
    if entries.len() < 2 {
        return String::new();
    }
    let items: Vec<String> = entries
        .iter()
        .map(|e| format!("<li>{}</li>", esc(e)))
        .collect();
    format!(
        "<h2>Timeline</h2><ul class=\"timeline\">{}</ul>",
        items.join("")
    )
}

/// G26: the welcome panel markup. Pure over the starter OPML.
pub(crate) fn welcome_panel_html() -> String {
    use std::fmt::Write as _;
    let feeds = parse_opml(STARTER_OPML);
    let mut rows = String::new();
    for (key, label, topics) in WELCOME_PACKS {
        let n = feeds
            .iter()
            .filter(|(_, _, t)| topics.split(',').any(|w| w == *t))
            .count();
        if n == 0 {
            continue;
        }
        let _ = write!(
            rows,
            "<label class=\"pack\"><input type=\"checkbox\" name=\"pack\" value=\"{key}\" checked> <strong>{label}</strong> · {n} feeds</label>"
        );
    }
    format!(
        "<div class=\"panel welcome\"><h2>Welcome to Rainbow</h2><p>A self-hosted reading feed. Pick a few topics and Rainbow will check their feeds from now on; stories appear as they publish. You can add or remove sources any time on <a href=\"/sources\">Sources</a>.</p><form data-action=\"add-pack\">{rows}<button>Add selected</button></form><p class=\"note\">This panel disappears once you have a source. Prefer one feed at a time? Use the Add form on /sources.</p></div>"
    )
}

/// F14: the compact "What changed" section above the prose. Bounded: at
/// most three added and three removed lines, then a "+N more" note; the
/// preserved-versions disclosure above carries the rest.
pub(crate) fn what_changed_html(conn: &Connection, s: &Story) -> String {
    use std::fmt::Write as _;
    let Some((seen_rev, added, removed)) = what_changed(conn, s) else {
        return String::new();
    };
    let mut items = String::new();
    let cap = 3;
    for line in added.iter().take(cap) {
        let _ = write!(items, "<li class=\"add\">+ {}</li>", esc(line));
    }
    for line in removed.iter().take(cap) {
        let _ = write!(items, "<li class=\"del\">− {}</li>", esc(line));
    }
    let more = added.len().saturating_sub(cap) + removed.len().saturating_sub(cap);
    let more_note = if more > 0 {
        format!("<li class=\"note\">+{more} more lines in the preserved versions.</li>")
    } else {
        String::new()
    };
    format!(
        "<section class=\"panel changed\"><h2>What changed</h2><p class=\"note\">Since you read revision {seen_rev}.</p><ul>{items}{more_note}</ul></section>"
    )
}

pub(crate) fn worth_it_html(conn: &Connection, now_ts: i64) -> String {
    let Some(id) = weekly_worth_it(conn, now_ts) else {
        return String::new();
    };
    let Some(s) = get_story(conn, id) else {
        return String::new();
    };
    format!(
        "<section class=\"panel\"><h2>Was this worth your time?</h2><p class=\"note\">One older story, picked at random. Answering is optional.</p><p><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a></p><div class=\"feedback-row\"><button class=\"btn\" data-action=\"feedback\" data-id=\"{id}\" data-kind=\"worth-it\">Worth it</button><button class=\"btn\" data-action=\"feedback\" data-id=\"{id}\" data-kind=\"not-worth-it\">Not worth it</button></div></section>",
        title = esc(&s.title)
    )
}
