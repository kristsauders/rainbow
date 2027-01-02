//! Presentation seam (G19 step 3, moved verbatim out of main.rs): feed
//! cards, catch-up digest, day markers, relative time and the page shell.

#[cfg(feature = "cloud")]
use crate::active_visit;
use crate::{
    CSS, EvidencePassage, JS, PAGE_SIZE, PWA_HEAD, STARTER_OPML, Story, WELCOME_PACKS,
    article_fetch_config, background_for, changed_since_read, clean_summary, comparison_for,
    config_entries, dedupe_versions, feature_enabled, feed_order_with, figures_for_story,
    get_story, gists_for, gravity_adjacent, linkify_urls, load_stories_lite, meta_line, now,
    parse_opml, quiet_source_names, read_map, read_next, reading_time, scheduler_config,
    source_health_detail, story_timeline_entries, summary_for, thumbs_for, timeline_content_key,
    topic_deltas, url_encode, weekly_worth_it, what_changed,
};
use rainbow_config::ui_defaults_from;
use rainbow_core::{Figure, MONTHS, esc, esc_md, plain_text, truncate_lead};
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
    // C02: the cloud topic view renders the same gist cards as the cloud
    // feed; the local view keeps its reader cards (lead form, actions,
    // thumbs) unchanged.
    #[cfg(feature = "cloud")]
    let mut cards = String::new();
    #[cfg(feature = "cloud")]
    for s in ordered
        .iter()
        .skip((pg - 1).saturating_mul(PAGE_SIZE))
        .take(PAGE_SIZE)
    {
        cards.push_str(&cloud_card_inner(
            s,
            gists.get(&s.id).map(String::as_str),
            now_ts,
        ));
    }
    #[cfg(not(feature = "cloud"))]
    let mut cards = {
        let reads = read_map(conn);
        let forms = feature_enabled(&config_entries(), "forms");
        let thumbs = if feature_enabled(&config_entries(), "images") {
            thumbs_for(conn, &ids)
        } else {
            HashMap::new()
        };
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
                thumbs.get(&s.id).copied(),
            ));
        }
        cards
    };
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

/// G15: feed cards. The day dividers that used to open each day group
/// were removed on owner direction 2027-01-01: the learned order is
/// significance-first, not day-monotonic, so the dividers stepped back
/// and forth, and every card already carries its own relative age.
pub(crate) fn render_feed_cards(conn: &Connection, stories: &[Story], now_ts: i64) -> String {
    let stories = dedupe_versions(conn, stories.to_vec());
    let ids: Vec<i64> = stories.iter().map(|s| s.id).collect();
    let gists = gists_for(conn, &ids);
    // C02: the cloud feed renders gist cards (title/source/time/topic/
    // gist/link) with no reader actions, no per-user read state and no
    // images; the local feed keeps its cards byte-identical.
    #[cfg(feature = "cloud")]
    let mut out = String::new();
    #[cfg(feature = "cloud")]
    for s in &stories {
        out.push_str(&cloud_card_inner(
            s,
            gists.get(&s.id).map(String::as_str),
            now_ts,
        ));
    }
    #[cfg(not(feature = "cloud"))]
    let out = {
        let reads = read_map(conn);
        let forms = feature_enabled(&config_entries(), "forms");
        let thumbs = if feature_enabled(&config_entries(), "images") {
            thumbs_for(conn, &ids)
        } else {
            HashMap::new()
        };
        let mut out = String::new();
        for (i, s) in stories.iter().enumerate() {
            out.push_str(&card_inner(
                s,
                now_ts,
                i == 0,
                false,
                gists.get(&s.id).map(String::as_str),
                changed_since_read(&reads, s),
                card_form(s, i == 0, forms),
                thumbs.get(&s.id).copied(),
            ));
        }
        out
    };
    out
}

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

/// C02: the cloud header nav, exactly four items (cloud-plan.md §2):
/// Feed, Topics, Search, About. The brand link and the client-side
/// layout/theme controls stay in the cloud header too. This is the one
/// contract both the cloud renderer and the c02 tests read, so the nav
/// can never drift from the matrix. Unused in a local lib build (the
/// local nav has its own item list), hence the narrow allowance.
#[cfg_attr(not(feature = "cloud"), allow(dead_code))]
pub(crate) const CLOUD_NAV_ITEMS: [(&str, &str); 4] = [
    ("Feed", "/feed"),
    ("Topics", "/topics"),
    ("Search", "/search"),
    ("About", "/about"),
];

/// The header nav. The local build keeps every local surface (the
/// markup is unchanged, item for item); the cloud build renders exactly
/// [`CLOUD_NAV_ITEMS`]. Brand link and layout/theme selects are added
/// by `page_with_head` around this in both builds.
pub(crate) fn nav_html() -> String {
    use std::fmt::Write as _;
    // C02: cloud nav is the four public items; local nav is unchanged.
    #[cfg(feature = "cloud")]
    let items: &[(&str, &str)] = &CLOUD_NAV_ITEMS;
    #[cfg(not(feature = "cloud"))]
    let items: &[(&str, &str)] = &[
        ("Feed", "/feed"),
        ("Topics", "/topics"),
        ("Saved", "/saved"),
        ("Sources", "/sources"),
        ("Search", "/search"),
        ("Changes", "/what-changed"),
        ("Settings", "/settings"),
    ];
    let mut out = String::from("<nav aria-label=\"Main\">");
    for (label, href) in items {
        let _ = write!(out, "<a href=\"{href}\">{label}</a>");
    }
    out.push_str("</nav>");
    out
}

pub(crate) fn page(title: &str, body: &str) -> String {
    page_with_head(title, body, "")
}

/// C12 (owner decision 2027-01-01): the cloud build renders the public
/// brand **Meadow News** in its page titles and header; the local build
/// keeps the Rainbow brand and the local surface is untouched. Code
/// identifiers stay `rainbow` everywhere - this is presentation only.
#[cfg(feature = "cloud")]
pub(crate) const BRAND: &str = "Meadow News";
#[cfg(not(feature = "cloud"))]
pub(crate) const BRAND: &str = "Rainbow";

/// C12: the cloud footer (the card's "footer links"): the brand line and
/// the two static pages. Local pages carry no footer (the shell stays
/// byte-identical there).
#[cfg(feature = "cloud")]
pub(crate) fn cloud_footer_html() -> String {
    "<footer class=\"site-foot\"><p class=\"foot-brand\">Meadow News: a free, anonymous news feed of short gists with links to the publishers.</p><p class=\"foot-links\"><a href=\"/about\">About</a><a href=\"/privacy\">Privacy</a></p></footer>"
        .to_string()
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
    // C12: the cloud footer between </main> and the bundle script; the
    // local build renders nothing there.
    #[cfg(feature = "cloud")]
    let footer = cloud_footer_html();
    #[cfg(not(feature = "cloud"))]
    let footer = String::new();
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title} · {brand}</title><link rel="icon" href="data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20viewBox='0%200%2032%2032'%3E%3Crect%20width='32'%20height='32'%20rx='7'%20fill='%2327272a'/%3E%3Crect%20x='8'%20y='10'%20width='16'%20height='4'%20rx='2'%20fill='%23fafafa'/%3E%3Crect%20x='8'%20y='18'%20width='10'%20height='4'%20rx='2'%20fill='%23a1a1aa'/%3E%3C/svg%3E"><link rel="stylesheet" href="/assets/ui.css?v={cssv}"><script src="/assets/boot.js?v={bootv}"></script>{pwa}{head_extra}</head><body{cv}><a class='skip' href='#main'>Skip to feed</a><header><a class="brand" href="/feed">{brand}</a>{nav}<div class="controls"><label class="sr" for="layout">Layout</label><select id="layout" aria-label="Layout"><option value="reading">Reading</option><option value="index">Index</option></select><label class="sr" for="theme">Theme</label><select id="theme" aria-label="Theme"><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></div></header><main id="main" tabindex="-1">{body}</main>{footer}<script src="/assets/ui.js?v={jsv}" defer></script></body></html>"#,
        title = esc(title),
        brand = BRAND,
        nav = nav_html(),
        pwa = PWA_HEAD,
        head_extra = head_extra,
        cv = cv,
        cssv = css_version(),
        jsv = js_version(),
        bootv = boot_version(),
        footer = footer,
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
/// Brief lede suppression and the Long reading pace. `thumb` is the stored
/// lead image `(asset_id, width, height)` for the feature.images feed card.
#[allow(clippy::too_many_arguments)]
pub(crate) fn card_inner(
    s: &Story,
    now_ts: i64,
    lead: bool,
    saved: bool,
    gist: Option<&str>,
    changed: bool,
    form: Option<&'static str>,
    thumb: Option<(i64, i64, i64)>,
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
    // Owner 2027-01-01: the feed lead image (feature.images). Lazy, async
    // decoded, and width/height set from the stored asset so the browser
    // reserves the box and the page never shifts.
    let thumb_html = thumb.map_or_else(String::new, |(aid, w, h)| {
        format!(
            "<img class=\"thumb\" loading=\"lazy\" decoding=\"async\" src=\"/media/{aid}\" width=\"{w}\" height=\"{h}\" alt=\"\">"
        )
    });
    format!(
        "<article class=\"card{lead_cls}\" id=\"story-{id}\"{data_form} data-action=\"open-sheet\" data-id=\"{id}\"><h2><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a></h2>{thumb}{meta}{lede}<div class=\"acts\">{save_btn}<button class=\"ghost\" data-action=\"listen\" data-id=\"{id}\">Listen</button><button class=\"ghost\" data-action=\"hide\" data-id=\"{id}\" title=\"Mark as read without opening\">Read</button></div></article>",
        lead_cls = if lead { " lead" } else { "" },
        id = s.id,
        data_form = form.map_or_else(String::new, |f| format!(" data-form=\"{f}\"")),
        title = esc(&s.title),
        thumb = thumb_html,
        meta = meta_line(s, now_ts, changed, reading_min),
        lede = lede,
        save_btn = save_btn,
    )
}

/// C02: the cloud feed card — title (link to the story), source,
/// relative time, topic, gist and the story link, and nothing else. No
/// save/listen/read actions (the cloud keeps no per-user state), no
/// images, no reader tools. The gist is the only story text a card may
/// carry: the stored summary column can be the article's opening (feeds
/// without a description store their lead there), so no summary
/// fallback. `data-topic` carries the topic for the client-side
/// filter (C03) without any server state.
#[cfg(feature = "cloud")]
pub(crate) fn cloud_card_inner(s: &Story, gist: Option<&str>, now_ts: i64) -> String {
    use std::fmt::Write as _;
    let lede = match gist.filter(|g| !g.trim().is_empty()) {
        Some(g) => {
            // Same sentence-aware truncation as the local card.
            format!("<p class=\"lede\">{}</p>", esc(&truncate_lead(g, 320)))
        }
        None => String::new(),
    };
    let when = relative_time(s.published, now_ts);
    let when_html = if when.is_empty() {
        String::new()
    } else {
        let iso = iso_day(s.published);
        if iso.is_empty() {
            format!("<span>{}</span>", esc(&when))
        } else {
            format!("<time datetime=\"{iso}\">{}</time>", esc(&when))
        }
    };
    let mut meta = format!("<span class=\"src\">{}</span>", esc(&s.source));
    if !when_html.is_empty() {
        let _ = write!(meta, "<span class=\"dot\">·</span>{when_html}");
    }
    let _ = write!(
        meta,
        "<span class=\"dot\">·</span><a href=\"/feed?topic={}\">{}</a>",
        url_encode(&s.topic),
        esc(&s.topic)
    );
    // Owner 2027-01-01: the whole card is a tap target like the local
    // feed (data-action open-story, handled in 60-listeners.js: it
    // navigates unless the click landed on a nested link, so the topic
    // link and the headline keep their own targets).
    format!(
        "<article class=\"card\" id=\"story-{id}\" data-topic=\"{topic_attr}\" data-action=\"open-story\" data-id=\"{id}\"><h2><a href=\"/story/{id}\">{title}</a></h2><p class=\"meta\">{meta}</p>{lede}</article>",
        id = s.id,
        topic_attr = esc(&s.topic),
        title = esc(&s.title),
    )
}

/// C20 follow-up (owner 2027-01-02): the previous and next story ids around
/// `id` in the feed order - the active visit list that /feed pages slice, so
/// swipe left/right on a cloud story page moves through the same order the
/// feed shows (the local reader sheet's own swipe does the same over the
/// page's cards). `(None, None)` when the id is not in the list.
#[cfg(feature = "cloud")]
pub(crate) fn feed_neighbors(ids: &[i64], id: i64) -> (Option<i64>, Option<i64>) {
    match ids.iter().position(|x| *x == id) {
        Some(i) => (
            i.checked_sub(1).and_then(|j| ids.get(j).copied()),
            ids.get(i + 1).copied(),
        ),
        None => (None, None),
    }
}

/// C02: the cloud story page (cloud-plan.md §2): title, source,
/// relative time, topic, the gist and the "Read at source" link. No
/// article body, no images, no reader tools, no feedback/save/ask/
/// research/why — those are local-reader surfaces. Read-only: it never
/// enqueues jobs and never touches per-user state. The gist panel keeps
/// its grounding attribution; an absent gist stays absent (never
/// fabricated).
#[cfg(feature = "cloud")]
pub(crate) fn cloud_story_html(conn: &Connection, s: &Story, now_ts: i64) -> String {
    let when = relative_time(s.published, now_ts);
    let when_html = if when.is_empty() {
        String::new()
    } else {
        let iso = iso_day(s.published);
        if iso.is_empty() {
            format!("<span>{}</span>", esc(&when))
        } else {
            format!("<time datetime=\"{iso}\">{}</time>", esc(&when))
        }
    };
    let gist = gist_html(conn, s, false);
    // Only http(s) URLs become the link out (the same guard as the
    // local "Open original" control); an unlinkable URL shows nothing.
    let read_link = if is_linkable_url(&s.url) {
        format!(
            "<a class=\"btn primary\" href=\"{}\" target=\"_blank\" rel=\"noopener\">Read at source <span aria-hidden=\"true\">↗</span></a>",
            esc(&s.url)
        )
    } else {
        String::new()
    };
    let actions = if read_link.is_empty() {
        String::new()
    } else {
        format!("<div class=\"reader-actions\">{read_link}</div>")
    };
    // C20 follow-up (owner 2027-01-02): swipe left/right moves to the next /
    // previous story in the feed order (the active visit list). The data
    // attributes carry the neighbour ids; they are absent at the ends or
    // when the story is not in the visit (the shared JS no-ops then).
    let (visit_ids, _) = active_visit(conn).unwrap_or_default();
    let (prev_id, next_id) = feed_neighbors(&visit_ids, s.id);
    let prev_attr = prev_id.map_or_else(String::new, |id| format!(" data-prev=\"{id}\""));
    let next_attr = next_id.map_or_else(String::new, |id| format!(" data-next=\"{id}\""));
    page(
        &s.title,
        &format!(
            "<article class=\"article\"{prev_attr}{next_attr}><p class=\"kicker\"><a href=\"/feed\">← Feed</a><span class=\"sep\">·</span><a href=\"/feed?topic={topic_href}\">{topic}</a></p><h1>{title}</h1><div class=\"byline\"><span class=\"src\">{source}</span>{when_html}</div>{gist}{actions}</article>",
            title = esc(&s.title),
            source = esc(&s.source),
            topic = esc(&s.topic),
            topic_href = url_encode(&s.topic),
            when_html = when_html,
            gist = gist,
            actions = actions,
        ),
    )
}

/// C02: the cloud search match set — story ids whose title, source or
/// current-revision gist contains any query term, in significance/
/// recency order and capped at the rank limit. The summary column is
/// deliberately not read: it can be the article opening (feeds without
/// a description store their lead there), and cloud search is title +
/// gist + source only (cloud-plan.md §2).
#[cfg(feature = "cloud")]
fn cloud_search_rank_ids(conn: &Connection, terms: &[String]) -> Vec<i64> {
    let mut ids = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT s.id, s.title, s.source,
                (SELECT ss.body FROM story_summaries ss
                  WHERE ss.story_id = s.id AND ss.revision = s.revision) AS gist
         FROM stories s
         ORDER BY s.significance DESC, s.published DESC, s.id DESC",
    ) && let Ok(rows) = st.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    }) {
        for row in rows.flatten() {
            let (id, title, source, gist) = row;
            let hay = format!("{title} {source} {}", gist.unwrap_or_default()).to_lowercase();
            if terms.iter().any(|t| hay.contains(t)) {
                ids.push(id);
                if ids.len() >= crate::SEARCH_RANK_CAP {
                    break;
                }
            }
        }
    }
    ids
}

/// C02: the cloud search page (cloud-plan.md §2): title + gist + source
/// only. No article text is matched or served (see
/// [`cloud_search_rank_ids`]); the results are the same gist cards as
/// the feed. Deterministic lexical match in significance/recency order,
/// paginated like the local search.
#[cfg(feature = "cloud")]
pub(crate) fn cloud_search_html(conn: &Connection, q: &str, page_num: usize) -> String {
    use std::fmt::Write as _;
    let terms: Vec<String> = if q.trim().is_empty() {
        Vec::new()
    } else {
        crate::keywords(q.trim())
    };
    // Rank the whole match set (capped), then paginate the id list, so
    // only one page of rows is ever rendered (same shape as local).
    let ranked: Vec<i64> = if terms.is_empty() {
        vec![]
    } else {
        cloud_search_rank_ids(conn, &terms)
    };
    let total = ranked.len();
    let total_pages = total.div_ceil(crate::SEARCH_PAGE_SIZE);
    let start = (page_num - 1).saturating_mul(crate::SEARCH_PAGE_SIZE);
    // Map the ranked ids to body-less rows, keeping the rank order.
    let lite = crate::load_stories_lite(conn);
    let page_ids: Vec<i64> = if start < total {
        ranked[start.min(total)..total.min(start.saturating_add(crate::SEARCH_PAGE_SIZE))].to_vec()
    } else {
        vec![]
    };
    let results: Vec<&Story> = page_ids
        .iter()
        .filter_map(|id| lite.iter().find(|s| s.id == *id))
        .collect();
    let result_ids: Vec<i64> = results.iter().map(|s| s.id).collect();
    let gists = crate::gists_for(conn, &result_ids);
    let now_ts = crate::now();
    let mut cards = String::new();
    for s in &results {
        cards.push_str(&cloud_card_inner(
            s,
            gists.get(&s.id).map(String::as_str),
            now_ts,
        ));
    }
    // Honest count line (total matches, not just this page), as local.
    let summary_line = if q.trim().is_empty() {
        "Search titles, gists and sources.".to_string()
    } else {
        let base = if total >= crate::SEARCH_RANK_CAP {
            format!("{}+ result(s)", crate::SEARCH_RANK_CAP)
        } else {
            format!("{total} result(s)")
        };
        if total_pages > 1 {
            format!("{base}, page {page_num} of {total_pages}")
        } else {
            base
        }
    };
    let mut pager = String::new();
    if total_pages > 1 {
        if page_num > 1 {
            let _ = write!(
                pager,
                "<a class=\"btn\" href=\"/search?q={}&page={}\">Previous</a> ",
                url_encode(q),
                page_num - 1
            );
        }
        if page_num < total_pages {
            let _ = write!(
                pager,
                "<a class=\"btn\" href=\"/search?q={}&page={}\">Next</a>",
                url_encode(q),
                page_num + 1
            );
        }
    }
    let pager_html = if pager.is_empty() {
        String::new()
    } else {
        format!("<div class=\"pager\">{pager}</div>")
    };
    page(
        "Search",
        &format!(
            "<div class=\"page-head\"><h1 class=\"page-title\">Search</h1><p>{summary_line}</p></div><form class=\"search-form\" method=\"get\"><input name=\"q\" value=\"{q}\" placeholder=\"Search the feed\" aria-label=\"Search\"><button>Search</button></form>{cards}{pager_html}",
            q = esc(q),
        ),
    )
}

/// C12: the site links the About/Privacy pages render, read from the
/// `[cloud]` config knobs (`cloud.base_url`, `cloud.contact_url`,
/// `cloud.download_url`). Every link is optional: an unset value renders
/// plainly-marked placeholder text, never a dead link and never a
/// personal email baked into the code (cloud-plan.md §12: the contact
/// method is an owner decision, never a repo value).
#[cfg(feature = "cloud")]
#[derive(Default)]
pub(crate) struct CloudSiteLinks {
    /// `cloud.base_url`
    pub base: Option<String>,
    /// `cloud.contact_url`
    pub contact: Option<String>,
    /// `cloud.download_url`
    pub download: Option<String>,
}

/// C12: the opt-out/takedown contact line shared by /about and /privacy.
/// Configured: a plain link. Unset: a clearly-marked placeholder.
#[cfg(feature = "cloud")]
fn contact_line(contact_url: Option<&str>) -> String {
    match contact_url {
        Some(url) => format!(
            "<p><a href=\"{}\">Contact for opt-out, takedown and corrections</a></p>",
            esc(url)
        ),
        None => "<p class=\"note\">Placeholder: the opt-out and takedown contact address is being set up; it will appear here.</p>".to_string(),
    }
}

/// C12: the local reader's download line. Configured (`cloud.download_url`,
/// filled by the C19/C20-era releases): a plain link to the releases page.
/// Unset: a clearly-marked placeholder, because no release exists yet.
#[cfg(feature = "cloud")]
fn download_line(download_url: Option<&str>) -> String {
    match download_url {
        Some(url) => format!(
            "<p><a class=\"btn\" href=\"{}\">Download the local reader</a></p><p class=\"note\">Free software for your own machine; the link points at the project's releases page.</p>",
            esc(url)
        ),
        None => "<p class=\"note\">Placeholder: the first release is not out yet. The download link for the local reader will appear here when it is.</p>".to_string(),
    }
}

/// C12: the canonical `<link>` for the static pages, from `cloud.base_url`
/// when configured (the template ships a placeholder until deploy). The
/// trailing slash is normalised so `base + path` is one clean URL; the
/// value is config-author supplied and validated https, escaped here.
#[cfg(feature = "cloud")]
fn canonical_head(links: &CloudSiteLinks, path: &str) -> String {
    match links.base.as_deref() {
        Some(base) => format!(
            "<link rel=\"canonical\" href=\"{}{path}\">",
            esc(base.trim_end_matches('/'))
        ),
        None => String::new(),
    }
}

/// C12: the /about page (cloud-plan.md §2): what the site is, the
/// philosophy in plain words (adapted from docs/philosophy.md), how a gist
/// is made, what is never done, the privacy promise, sources and
/// attribution, the local reader download and the opt-out/takedown
/// contact. Every claim here is checked against the implemented posture
/// (C06 discard + TDM opt-outs, C09 read-only + no cookies, C11 aggregate
/// logs); the copy promises nothing the code does not do.
#[cfg(feature = "cloud")]
pub(crate) fn about_html(links: &CloudSiteLinks) -> String {
    let body = format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">About {brand}</h1></div>\
         <div class=\"doc-page\">\
         <section><h2>What this is</h2>\
         <p>{brand} is a free, anonymous news feed. Each story is a short summary, a gist, written by a machine and checked against the article it came from, with a link to the original at the publisher. There is no full article text, no images, no accounts and no ads here.</p>\
         <p>The aim is simple: spend a little time here and you will understand the world somewhat better. Then you can go and live in it. A short visit is a success, and so is a day without opening the feed. There are no streaks, badges, breaking banners or notifications to pull you back; the feed is a tool, not a habit to be hooked.</p></section>\
         <section><h2>How a gist is made</h2><ul>\
         <li>The service fetches the publisher's public article text through a guarded fetcher: once per page, politely, behind robots.txt, and only where the publisher is welcome.</li>\
         <li>A language model writes a short, plain summary grounded in that text. Every reply is checked against the article, and a gist that fails its grounding checks is not published. Contested claims are attributed the way the source states them, never as established fact.</li>\
         <li>When the model is unavailable or a reply fails its checks, the story keeps an extractive summary chosen from the publisher's own feed description. The reader never waits on a model.</li>\
         <li>When a gist is done, the full article text is discarded. The service keeps the gist and the link, not the article.</li>\
         <li>If a publisher opts out of text and data mining, in robots.txt or in its terms, the service does not fetch its full text; such sources appear with extractive summaries from their feed description only.</li></ul></section>\
         <section><h2>What we never do</h2><ul>\
         <li>No accounts, no cookies, no tracking and no analytics scripts.</li>\
         <li>No article images and no full article text, ever. The feed is gists and links.</li>\
         <li>No ads, no paid tier and no sponsored placement. The service is free and stays free.</li>\
         <li>No engagement tricks: no streaks, rewards, urgency or autoplay designed to keep you pulling.</li>\
         <li>No inferences about who you are. The machine is a clerk, not a columnist: it gathers, sorts, compares and quotes. It has no opinions and does not pretend to be a person.</li></ul></section>\
         <section><h2>Privacy, plainly</h2>\
         <p>The site asks for nothing about you. There are no sign-ins, no cookies and no third-party requests: every page loads its own assets from this site alone. The server keeps aggregate operational numbers only (request counts, status codes, how long things took), which identify no one; the logs carry no IP addresses, no query text and no article text. The topic choices you make on the Topics page live only in your browser and are never sent to the server.</p>\
         <p><a href=\"/privacy\">Read the privacy page</a> for the full, plain-language list.</p></section>\
         <section><h2>Sources and attribution</h2>\
         <p>Stories come from a curated list of publisher feeds. Every card names its publisher and links to the original article; reading at the source is always one tap away and never discouraged. The full text is never republished here, and fetching stays conservative: once per page, slowly, and never where a publisher says no.</p></section>\
         <section><h2>Run the full reader yourself</h2>\
         <p>The complete version of this product runs on your own machine: the local reader fetches your own sources, keeps everything local and private, and has every feature (full text, images, search, saved items, ask and research). It is free software.</p>{download}</section>\
         <section><h2>Opt-out and takedown</h2>\
         <p>Publishers and authors are in charge of their own work. To exclude a source, ask for a story or gist to be removed, or report an error, use the contact below. Opt-outs are honoured automatically (no full text is fetched from opted-out sources) and takedown requests are actioned, not buried.</p>{contact}</section>\
         </div>",
        brand = BRAND,
        download = download_line(links.download.as_deref()),
        contact = contact_line(links.contact.as_deref()),
    );
    page_with_head("About", &body, &canonical_head(links, "/about"))
}

/// C12: the /privacy page (cloud-plan.md §4: "a privacy page stating the
/// 'no data' model in plain language"). The honest scope: the service
/// collects no personal data and keeps aggregate operational counts only
/// (C11); it never claims to speak for browsers, networks or intermediaries.
#[cfg(feature = "cloud")]
pub(crate) fn privacy_html(links: &CloudSiteLinks) -> String {
    let body = format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">Privacy</h1><p>What this service collects, in plain words.</p></div>\
         <div class=\"doc-page\">\
         <section><h2>The short version</h2>\
         <p>{brand} collects no personal data. There are no accounts, no cookies, no analytics and no tracking. The site cannot build a profile of you, because it never learns anything about you.</p></section>\
         <section><h2>What the server keeps</h2><ul>\
         <li>Aggregate operational numbers: request counts, status codes, timing, cache state, and pipeline and budget counters. They identify no one and are kept on the server for about 14 days.</li>\
         <li>Nothing reader-side. No IP addresses are logged, and no user agents, query text, article text or secrets appear in the logs.</li>\
         <li>Abuse limits hold request addresses in memory for the length of a rate-limit window, and never store or log them.</li></ul></section>\
         <section><h2>What your browser keeps</h2>\
         <p>Your topic selection and your layout and theme choices live in this browser's local storage. They are never sent to the server.</p></section>\
         <section><h2>Articles and gists</h2><ul>\
         <li>Full article text is fetched only to write a gist, then discarded in the same step. It is never stored and never served.</li>\
         <li>Publishers' text-and-data-mining and AI opt-outs are respected before any fetch.</li>\
         <li>The site is read-only (it accepts GET and HEAD requests) and rate-limited to stay fast for everyone.</li></ul></section>\
         <section><h2>What we cannot speak for</h2>\
         <p>This page describes the service. Your browser, your network and any intermediary in between see ordinary request information; that is outside what this service controls or collects.</p></section>\
         <section><h2>Contact</h2>{contact}</section>\
         </div>",
        brand = BRAND,
        contact = contact_line(links.contact.as_deref()),
    );
    page_with_head("Privacy", &body, &canonical_head(links, "/privacy"))
}

/// C12: the `/robots.txt` served by the cloud build. The public surface is
/// crawlers' food: every article lives at its publisher, this service
/// serves gists and links, and it honours robots.txt and TDM/AI opt-outs
/// per source. The sitemap is deliberately absent (the feed is the index);
/// revisit if the surface grows.
#[cfg(feature = "cloud")]
pub(crate) const ROBOTS_TXT: &str = concat!(
    "# Meadow News: a public feed of short gists with links to the publishers.\n",
    "# Every article lives at its publisher; this service serves summaries and\n",
    "# links only, and it honours robots.txt and TDM/AI opt-outs per source.\n",
    "User-agent: *\n",
    "Allow: /\n",
);

/// C03: one-line descriptions for the topics the starter pack and common
/// feeds use, so the cloud picker can say what a topic covers without a
/// server-side topic table. Topics outside the map get an honest
/// data-derived line instead of an invented description.
#[cfg(feature = "cloud")]
const TOPIC_BLURBS: [(&str, &str); 13] = [
    ("world", "World and national news"),
    ("us", "United States news"),
    ("politics", "Politics and policy"),
    ("ai-tech", "Technology and AI"),
    ("tech", "Technology"),
    ("science", "Science and research"),
    ("astronomy", "Space, telescopes and the night sky"),
    ("math", "Mathematics and proofs"),
    ("education", "Schools, teaching and learning"),
    ("health", "Health and medicine"),
    ("culture", "Arts, ideas and community life"),
    ("community", "Local community news"),
    ("sports", "Sports"),
];

/// C03: the description shown on a picker row. Known topics get the
/// curated line; anything else gets an honest label derived from the
/// data. The result can carry topic text from the database, so callers
/// escape it before rendering.
#[cfg(feature = "cloud")]
fn topic_blurb(topic: &str) -> String {
    match TOPIC_BLURBS.iter().find(|(t, _)| *t == topic) {
        Some((_, desc)) => (*desc).to_string(),
        None => format!("Stories tagged {topic}"),
    }
}

/// C03: the cloud /topics page (cloud-plan.md §3.4): the topic picker
/// plus every story as a card carrying its `data-topic`. The selection
/// itself lives only in the browser (`localStorage["rainbow-topics"]`,
/// applied by the shared ui.js bundle): the server never sees it, sets
/// no cookie, and the page is byte-identical for every visitor in the
/// window. Without JS every story stays visible, and the `?topic=` links
/// on the cards remain the server-side path.
///
/// C08: the relative times render from `now_ts`, which the sealed cache
/// passes as the window's render clock, so every visitor in a window
/// gets the same bytes; the unit tests pin a fixed clock.
#[cfg(feature = "cloud")]
pub(crate) fn cloud_topics_html(conn: &Connection, now_ts: i64) -> String {
    use std::fmt::Write as _;
    let tiles = topic_tiles(conn);
    if tiles.is_empty() {
        return page(
            "Topics",
            "<div class=\"page-head\"><h1 class=\"page-title\">Topics</h1></div><p class=\"empty\">No topics yet. Stories appear here as sources publish them.</p>",
        );
    }
    // Every story, in the same significance/recency order as the rest of
    // the cloud surface; the client filter hides the ones outside the
    // reader's selection.
    let stories = load_stories_lite(conn);
    let ids: Vec<i64> = stories.iter().map(|s| s.id).collect();
    let gists = gists_for(conn, &ids);
    let mut rows = String::new();
    for (t, n, _, _) in &tiles {
        let _ = write!(
            rows,
            "<label class=\"topic-choice\"><input type=\"checkbox\" value=\"{v}\"><span class=\"tc-name\">{name}</span><span class=\"tc-desc\">{desc}</span><span class=\"tc-count\">{n} {word}</span></label>",
            v = esc(t),
            name = esc(t),
            desc = esc(&topic_blurb(t)),
            n = n,
            word = if *n == 1 { "story" } else { "stories" },
        );
    }
    let mut cards = String::new();
    for s in &stories {
        cards.push_str(&cloud_card_inner(
            s,
            gists.get(&s.id).map(String::as_str),
            now_ts,
        ));
    }
    let body = format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">Topics</h1><p>Pick the topics you want to see. The choice stays in this browser; nothing is sent to the server.</p></div><div class=\"topic-chip\" id=\"topic-chip\"><span class=\"tc-label\" id=\"topic-chip-label\" role=\"status\">Showing all stories</span><button class=\"ghost\" id=\"topic-edit\" type=\"button\" disabled>Edit</button><button class=\"ghost\" id=\"topic-show-all\" type=\"button\" disabled>Show all</button></div><fieldset class=\"topic-picker\" id=\"topic-picker\"><legend>Choose topics</legend>{rows}</fieldset><noscript><p class=\"note\">JavaScript is off: every story below stays visible, and each card links to its topic feed.</p></noscript>{cards}"
    );
    page("Topics", &body)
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

/// Figures shown on the page/sheet: the typed, grounded sentences from the
/// stored extraction. While a figure's sentence is already visible in the
/// story timeline it is dropped there so the reader never sees the same
/// sentence twice. (The code-drawn SVG charts that once replaced this list
/// were removed 2027-01-01: mixed units made them uncomparable and the
/// labels collided; see docs/decisions.md.)
pub(crate) fn figures_html_for_story(conn: &Connection, s: &Story) -> String {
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
    // model summary exists (see story_timeline). Owner 2027-01-01: a
    // timeline needs at least two entries, and an entry repeating an
    // earlier one (same content once its leading date is stripped) is
    // dropped here too, so stored rows written before the guard are
    // cleaned on display without reprocessing.
    let mut timeline_html = String::new();
    if let Some(arr) = sum["timeline"].as_array() {
        let mut items: Vec<String> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for e in arr.iter().filter_map(|e| e.as_str()) {
            let key = timeline_content_key(e);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            items.push(format!("<li>{}</li>", esc(e)));
        }
        if items.len() >= 2 {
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
<li class=\"src-row\"><div class=\"src-main\"><strong>What changed</strong><span class=\"src-url\">Diary of preferences, feedback and learned changes.</span></div><div class=\"src-meta\"><a class=\"btn\" href=\"/what-changed\">Open diary</a></div></li></ul>",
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
