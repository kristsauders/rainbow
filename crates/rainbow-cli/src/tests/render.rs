//! render area tests, moved verbatim from the inline module in
//! main.rs (G19 step 1).
use super::*;
use crate::render::{
    card_form, card_inner, charts_from_spec, civil_from_days, day_label, iso_day, iso_day_offset,
    local_offset_secs, picture_rhythm, timeline_html, unix_day, weekday_name,
};
use rainbow_core::days_from_civil;
use rainbow_store::SCHEMA;

#[test]
fn s02_sentence_guard_drops_unverifiable_numbers_and_quotes() {
    let source = "The ceasefire agreed at 40% coverage. Officials said 'all quiet' on the border.";
    let reply = "- The ceasefire reached 40% coverage.\n- Officials said 'all quiet' on the border.\n- The war cost 99% of everything.\n- A short one.";
    let kept = guard_summary_sentences(reply, source);
    assert_eq!(kept.len(), 2, "only grounded sentences survive: {kept:?}");
    assert!(kept[0].contains("40%"));
    assert!(kept[1].contains("all quiet"));
    assert!(
        !kept.iter().any(|k| k.contains("99%")),
        "invented numbers drop"
    );
    // An all-INSUFFICIENT reply keeps nothing.
    assert_eq!(
        guard_summary_sentences("INSUFFICIENT", source),
        Vec::<String>::new()
    );
}

#[test]
fn split_sentences_keeps_dots_inside_words_intact() {
    // Regression: "Lemmy.world" used to split at its dot, mangling the
    // source label into a "world:** ..." fragment (found in the S04
    // live comparison sample).
    let parts = split_sentences("Framed by Lemmy.world: a user repost. Done.");
    assert_eq!(
        parts,
        vec!["Framed by Lemmy.world: a user repost.", " Done."]
    );
    assert_eq!(
        split_sentences("Version 0.1 shipped."),
        vec!["Version 0.1 shipped."]
    );
    let reply = "**Lemmy.world:** A user-submitted repost with enough words to pass.";
    let kept = guard_summary_sentences(reply, "any source text");
    assert_eq!(kept.len(), 1, "the whole labelled line survives: {kept:?}");
    assert!(kept[0].starts_with("**Lemmy.world:**"), "{}", kept[0]);
}

#[test]
fn figures_do_not_repeat_timeline_sentences() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let s = Story {
            id: 1,
            url: "https://example.invalid/1".into(),
            title: "T".into(),
            summary: "Output hit 55 percent.".into(),
            body: "Fighting lasted 40 days in March 2026. Sales rose $1.2 million. In April 2026 talks resumed.".into(),
            source: "s".into(),
            topic: "t".into(),
            lang: "en".into(),
            published: 0,
            significance: 1,
            independent: 1,
            revision: 1,
            corrected: false,
        };
    let tl = timeline_html(&s.body);
    assert!(tl.contains("Fighting lasted 40 days in March 2026"), "{tl}");
    let html = figures_html_for_story(&conn, &s);
    assert!(
        !html.contains("Fighting lasted"),
        "timeline sentence must not repeat as a figure: {html}"
    );
    assert!(
        html.contains("Sales rose $1.2 million"),
        "non-timeline body figure survives: {html}"
    );
    assert!(
        html.contains("Output hit 55 percent"),
        "summary figure survives: {html}"
    );
}

#[test]
fn u01_paragraphs_and_sheet_wiring() {
    let p = paragraphs("First para\nline two\n\n# Heading\n\nSecond <b>para</b>.");
    assert_eq!(p.matches("<p>").count(), 2);
    assert!(p.contains("<h2>Heading</h2>"));
    assert!(
        p.contains("Second para.</p>"),
        "display prose is plain text: {p}"
    );
    assert!(!p.contains("<b>"));
    assert!(
        JS.contains("function openSheet") && JS.contains("popstate") && JS.contains("closeSheet")
    );
    // Story-sheet parity and modal focus management: the sheet renders
    // the same trust panels as the full page and restores/traps focus.
    for needle in [
        "d.notice",
        "d.assets",
        "d.comparison_html",
        "d.gist_html",
        "function trapFocus",
        "function restoreOpener",
        "function closeHelp",
        "__helpOpener",
    ] {
        assert!(JS.contains(needle), "sheet JS missing {needle}");
    }
    assert!(CSS.contains("--accent-text") && CSS.contains("#sheet"));
}

#[test]
fn u03_two_layouts_same_actions_prepaint() {
    assert!(
        !CSS.contains("[data-layout=index] .card button{display:none}"),
        "index must keep Save/Listen"
    );
    assert!(CSS.contains("[data-layout=index] main{max-width:1100px"));
    assert!(CSS.contains("[data-layout=reading] main{max-width:680px"));
    // Index is its own direction: cool surface, steel accent, sans
    // display and tabular meta; Reading keeps warm paper and serif.
    assert!(CSS.contains("[data-layout=index]{"));
    assert!(CSS.contains("--accent:#2f5fa8"));
    assert!(CSS.contains("[data-layout=index][data-theme=dark]"));
    assert!(CSS.contains(
        "[data-layout=index] .card h2,[data-layout=index] .card.lead h2{font-family:var(--sans)"
    ));
    assert!(CSS.contains("[data-layout=index] .meta{font-size:.78rem;margin-bottom:.05rem;font-variant-numeric:tabular-nums}"));
    assert!(
        layout_script().contains("URLSearchParams") && layout_script().contains("rainbow-layout")
    );
    assert!(JS.contains("rainbow-layout") && JS.contains("history.replaceState"));
}

#[test]
fn t57_feed_day_markers_research_status_popstate_abort() {
    // T57/F25: infinite scroll must keep day dividers, so loadMore selects
    // day markers alongside cards.
    assert!(
        JS.contains("main .card, main .day-marker"),
        "loadMore must select day markers too"
    );
    // researchPage must check the POST status the way researchSheet does;
    // both entry points now carry the guard.
    assert!(
        JS.matches("if(!pr.ok){var pd=await pr.json()").count() >= 2,
        "research status guard must exist in both sheet and page"
    );
    // Back navigation must abort pending Ask/Research fetches, so the abort
    // runs in both closeSheet and the popstate handler.
    assert!(
        JS.matches("rbAbortAsk();rbAbortRes();").count() >= 2,
        "ask/research abort must run in both closeSheet and popstate"
    );
}

#[test]
fn ui_design_study_relative_time_compact_cards_and_fullscreen_reader() {
    assert_eq!(relative_time(0, 1_000_000), "");
    assert_eq!(relative_time(1000, 1030), "just now");
    assert_eq!(relative_time(1000, 1000 + 5 * 60), "5m ago");
    assert_eq!(relative_time(1000, 1000 + 3 * 3600), "3h ago");
    assert_eq!(relative_time(1000, 1000 + 2 * 86_400), "2d ago");
    assert_eq!(
        civil_from_days(days_from_civil(2026, 12, 30)),
        (2026, 12, 30)
    );
    let s = Story {
        id: 1,
        url: "https://ex.com".into(),
        title: "Headline".into(),
        summary: "Short summary.".into(),
        body: "Body.".into(),
        source: "Src".into(),
        topic: "topicname".into(),
        lang: "en".into(),
        published: 1000,
        significance: 77,
        independent: 1,
        revision: 4,
        corrected: false,
    };
    let lead = card_with(&s, 1000 + 3 * 3600, true);
    assert!(lead.contains("class=\"card lead\""));
    assert!(lead.contains("Src") && lead.contains("3h ago"));
    assert!(!lead.contains("revision") && !lead.contains("topicname"));
    assert!(!lead.contains("Ranked by significance"));
    // G30: the card carries the hide-without-opening control; the old
    // "no >Read< badge" guard is superseded by the explicit button.
    assert!(lead.contains("data-action=\"hide\""));
    assert!(lead.contains("data-action=\"open-sheet\"") && lead.contains("data-action=\"save\""));
    assert!(lead.contains("data-action=\"listen\""));
    let fixed = card_with(
        &Story {
            corrected: true,
            ..s
        },
        1000,
        false,
    );
    assert!(fixed.contains("corrected"));
    // Design study ships in the app with multiple options.
    assert!(
        DESIGN_STUDY.contains("Broadsheet")
            && DESIGN_STUDY.contains("Wire")
            && DESIGN_STUDY.contains("Night desk")
    );
    // Full-screen reader and typography tokens.
    assert!(CSS.contains("#sheet{position:fixed;inset:0"));
    assert!(CSS.contains(".reader h1") && CSS.contains("var(--serif)"));
    assert!(CSS.contains("header{position:sticky"));
    assert!(JS.contains("function readerHtml") && JS.contains("closeSheet"));
}

#[test]
fn topic_deltas_match_live_and_order_learned_lists() {
    // Perf fix 2026-12-30: the sort comparators used to call
    // topic_delta_live per comparison (~34k queries for a 1.6k
    // store, 1.9s topic pages); topic_deltas computes once per
    // distinct topic. This pins the equivalence and that the
    // learned order still honours explicit preferences.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,significance,published) VALUES
             ('https://ex.com/a','A','s','b','W','math',10,100),
             ('https://ex.com/b','B','s','b','W','world',10,100)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO preferences(topic,weight,updated) VALUES('math',4,100)",
        [],
    )
    .unwrap();
    let deltas = topic_deltas(&conn);
    for topic in ["math", "world"] {
        assert_eq!(
            deltas.get(topic),
            Some(&topic_delta_live(&conn, topic)),
            "delta map must match the live value for {topic}"
        );
    }
    // The preferred topic's story sorts first in the learned list.
    let ordered = load_stories_learned_lite(&conn);
    assert_eq!(ordered[0].topic, "math");
    assert_eq!(ordered[1].topic, "world");
}

#[test]
fn t31_pager_has_previous_and_next_and_sheet_traps_focus() {
    let p1 = pager_html(1, true, "");
    assert!(p1.contains("Next page") && !p1.contains("Previous page"));
    let p2 = pager_html(2, true, "");
    assert!(p2.contains("Previous page") && p2.contains("/feed?page=1"));
    assert!(p2.contains("Next page") && p2.contains("/feed?page=3"));
    assert_eq!(pager_html(1, false, ""), "");
    assert!(pager_html(2, false, "").contains("Previous page"));
    // A topic is carried through the links so pagination stays in topic.
    let pt = pager_html(2, true, "sci&tech");
    assert!(
        pt.contains("/feed?topic=sci%26tech&page=1")
            && pt.contains("/feed?topic=sci%26tech&page=3"),
        "topic pager links keep the percent-encoded topic: {pt}"
    );
    // The infinite-scroll hook: 40-feed.js queries `a.next` inside the
    // pager and replaces it with a scroll sentinel; if the class drops,
    // the feed silently loses endless scroll and becomes plain links.
    assert!(p1.contains("class=\"btn next\""));
    assert!(JS.contains("pager.querySelector('a.next')"));
    assert!(JS.contains("e.key==='Tab'") && JS.contains("querySelectorAll('a[href],button"));
}

#[test]
fn g15_day_labels_and_weekdays() {
    // Anchor: 2026-12-30 00:00 UTC is day 20817, a Wednesday; Dec 28
    // is the Monday two days earlier (the queue's own example).
    let wed = unix_day(1_798_588_800);
    assert_eq!(wed, 20_817);
    assert_eq!(days_from_civil(2026, 12, 30), wed);
    assert_eq!(civil_from_days(wed), (2026, 12, 30));
    assert_eq!(weekday_name(wed), "Wednesday");
    assert_eq!(weekday_name(wed - 2), "Monday");
    assert_eq!(day_label(wed, wed), "Today");
    assert_eq!(day_label(wed - 1, wed), "Yesterday");
    assert_eq!(day_label(wed - 2, wed), "Monday, Dec 28");
    // A different year adds the year; the weekday is checked against
    // the same function the label uses, so the test stays honest.
    let old = days_from_civil(2025, 10, 9);
    assert_eq!(
        day_label(old, wed),
        format!("{}, Oct 9, 2025", weekday_name(old))
    );
}

#[test]
fn iso_day_renders_calendar_days_and_empty_for_no_date() {
    // The <time datetime> formatting: zero-padded calendar day for the
    // given UTC offset (offset 0 is the UTC day), and non-positive
    // timestamps stay empty so callers can fall back to a plain span.
    // The local-offset behaviour of `iso_day` itself is pinned by
    // `iso_day_matches_local_divider_day`.
    assert_eq!(
        iso_day_offset(days_from_civil(2025, 10, 9) * 86_400, 0),
        "2025-10-09"
    );
    assert_eq!(
        iso_day_offset(days_from_civil(2026, 12, 30) * 86_400, 0),
        "2026-12-30"
    );
    // Any time within the day rounds to that day, regardless of clock.
    assert_eq!(
        iso_day_offset(days_from_civil(2026, 12, 30) * 86_400 + 86_399, 0),
        "2026-12-30"
    );
    assert_eq!(iso_day(0), "");
    assert_eq!(iso_day(-1), "");
}

#[test]
fn iso_day_matches_local_divider_day() {
    // T56/F24: the <time datetime> value is the story's LOCAL calendar
    // day — the same day the feed's day dividers use — so the
    // machine-readable date matches what the reader sees. A story
    // published 2026-12-31T04:00:00Z is still 2026-12-30 23:00 in
    // America/New_York (EST, UTC-5), so its local day and <time> are
    // 2026-12-30, while the plain UTC day would be 2026-12-31.
    let est = -5 * 3_600; // America/New_York in December (EST).
    let published = days_from_civil(2026, 12, 31) * 86_400 + 4 * 3_600; // 04:00Z.
    // The <time datetime> value: the local day, not the UTC day.
    assert_eq!(iso_day_offset(published, est), "2026-12-30");
    assert_eq!(
        iso_day_offset(published, 0),
        "2026-12-31",
        "the UTC day would disagree with the local divider"
    );
    // The day number the feed dividers compute for this timestamp is the
    // same Dec 30, so <time> and the divider agree on the day.
    let divider_day = unix_day(published + est);
    assert_eq!(civil_from_days(divider_day), (2026, 12, 30));
    // `iso_day` is the pure core at the host's own offset (wiring check,
    // independent of which timezone the test runs in).
    assert_eq!(
        iso_day(published),
        iso_day_offset(published, local_offset_secs())
    );
    // Empty stays empty at any offset.
    assert_eq!(iso_day_offset(0, est), "");
    assert_eq!(iso_day_offset(-1, est), "");
}

#[test]
fn g15_feed_day_dividers_track_day_changes_and_page_boundaries() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = |id: i64, published: i64| Story {
        id,
        url: format!("https://8.8.8.8/g15/{id}"),
        title: format!("Story {id}"),
        summary: "A summary.".into(),
        body: "Body text.".into(),
        source: "Fixture Wire (synthetic)".into(),
        topic: "world".into(),
        lang: "en".into(),
        published,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let ref_day = 20_817; // 2026-12-30, the visit's frozen day.
    let noon = |day: i64| day * 86_400 + 12 * 3600;
    let stories = vec![
        story(1, noon(ref_day)),
        story(2, noon(ref_day)),
        story(3, noon(ref_day)),
        story(4, noon(ref_day - 1)), // Yesterday
        story(5, noon(ref_day - 1)),
        story(6, 0),            // no published date: no divider, breaks no chain
        story(7, noon(20_810)), // Wednesday, Dec 23
    ];
    let html = render_feed_cards(&conn, &stories, 0, ref_day, None, false);
    // Page 1 always opens with a divider; one per real day change.
    assert_eq!(html.matches("class=\"day-marker\"").count(), 3);
    assert!(html.contains(">Today<"), "opens with Today");
    assert!(html.contains(">Yesterday<"), "day change gets Yesterday");
    assert!(
        html.contains(">Wednesday, Dec 23<"),
        "older day gets its weekday label"
    );
    // The Yesterday divider must precede the first Yesterday story.
    let marker = html.find(">Yesterday<").unwrap();
    let card4 = html.find("Story 4").unwrap();
    assert!(marker < card4, "divider sits above its day's cards");
    // A page that starts mid-day: the previous page's last day is
    // today, so the first (today) card gets no divider.
    let same_day = vec![story(1, noon(ref_day)), story(2, noon(ref_day))];
    let html = render_feed_cards(&conn, &same_day, 0, ref_day, Some(ref_day), false);
    assert_eq!(html.matches("class=\"day-marker\"").count(), 0);
    // ...but a different previous day still opens the page with one.
    let html = render_feed_cards(&conn, &same_day, 0, ref_day, Some(ref_day - 1), false);
    assert_eq!(html.matches("class=\"day-marker\"").count(), 1);
    assert!(html.contains(">Today<"));
}

#[test]
fn g16_catchup_digest_window_rank_and_exclusions() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let add = |id: i64, published: i64, sig: i64| {
        conn.execute(
                "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) VALUES(?1,?2,?3,'s','b','G16 Wire','world','en',?4,?5,1,1,0)",
                params![id, format!("https://8.8.8.8/g16/{id}"), format!("Story {id}"), published, sig],
            )
            .unwrap();
    };
    // Window (1000, 5000]: in-window unseen stories rank by
    // significance; out-of-window, read and seen stories stay out.
    add(1, 2000, 50); // in window, unseen
    add(2, 6000, 90); // after the visit: next digest, not this one
    add(3, 500, 80); // before the anchor: already covered
    add(4, 3000, 90); // in window but read
    add(5, 4000, 90); // in window but seen
    add(6, 3500, 10); // in window, lower rank
    mark_read(&conn, 4, 1, 9999);
    mark_seen(&conn, 5, 1, 9999);
    let ids: Vec<i64> = catchup_stories(&conn, 1000, 5000)
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(ids, vec![1, 6], "only in-window unseen, significance order");
    // The cap holds at 10 and keeps the highest significance.
    for i in 10..22i64 {
        add(i, 2500 + i, 100 + i);
    }
    let got = catchup_stories(&conn, 1000, 5000);
    assert_eq!(got.len(), 10, "the digest caps at 10");
    let ids: Vec<i64> = got.iter().map(|s| s.id).collect();
    assert_eq!(ids.first(), Some(&21), "highest significance leads");
    assert!(
        !ids.contains(&1) && !ids.contains(&6),
        "low-significance in-window stories drop at the cap"
    );
}

#[test]
fn g16_render_catchup_markup_and_empty() {
    assert_eq!(
        render_catchup(&[], 12_345),
        "",
        "empty digest renders nothing"
    );
    let mk = |id: i64, title: &str| Story {
        id,
        url: format!("https://8.8.8.8/g16/{id}"),
        title: title.to_string(),
        summary: "s".into(),
        body: "b".into(),
        source: "G16 Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 12_000,
        significance: 50,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let html = render_catchup(&[mk(7, "Big story")], 12_345);
    assert!(html.contains("class=\"catchup\""));
    assert!(html.contains("Since you were last here"));
    assert!(html.contains("data-action=\"catchup-seen\""));
    assert!(html.contains("data-ids=\"7\""));
    assert!(html.contains("href=\"/story/7\""));
    assert!(html.contains("G16 Wire"));
    assert!(
        html.contains("<time datetime=\""),
        "catch-up dates are semantic"
    );
    // A title carrying markup must not inject.
    let html = render_catchup(&[mk(8, "<script>alert(1)</script>")], 12_345);
    assert!(!html.contains("<script>"), "title is escaped");
    assert!(html.contains("&lt;script&gt;"));
}

#[test]
fn t10_feedback_from_ui_save_topic_adjust_undo_and_reset() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..3 {
        conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic) VALUES(?1,?2,'s','b','S','world')",
                params![format!("https://ex.com/{i}"), format!("Story {i}")],
            )
            .unwrap();
    }
    // Saving a story the first time records useful feedback; repeats do not double count.
    assert!(save_story(&conn, 1));
    assert!(record_feedback(&conn, 1, "useful"));
    assert!(!record_feedback(&conn, 1, "useful"), "deduped within 60s");
    assert!(record_feedback(&conn, 2, "useful"));
    let delta = topic_delta(&conn, "world");
    assert_eq!(delta, 0, "fewer than 3 signals leaves policy unchanged");
    assert!(record_feedback(&conn, 3, "useful"));
    assert!(
        topic_delta(&conn, "world") >= 1,
        "three useful signals now nudge ranking"
    );
    // Topic adjust updates explicit weight; diary undo restores the prior value.
    let cur: i64 = conn
        .query_row(
            "SELECT weight FROM preferences WHERE topic='world'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    set_preference(&conn, "world", cur - 1);
    let diary_id: i64 = conn
        .query_row("SELECT MAX(id) FROM diary", [], |r| r.get(0))
        .unwrap();
    assert!(undo_diary(&conn, diary_id));
    assert_eq!(
        conn.query_row::<i64, _, _>(
            "SELECT weight FROM preferences WHERE topic='world'",
            [],
            |r| r.get(0)
        )
        .unwrap_or(0),
        cur
    );
    // Reset clears learned feedback but keeps explicit preferences.
    set_preference(&conn, "science", 2);
    reset_learned_state(&conn);
    let fb: i64 = conn
        .query_row("SELECT COUNT(*) FROM feedback", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fb, 0);
    let pref: i64 = conn
        .query_row(
            "SELECT weight FROM preferences WHERE topic='science'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(pref, 2);
    assert!(JS.contains("function feedback") && JS.contains("function topicWeight"));
    assert!(
        JS.contains("function undoDiary")
            && JS.contains("function resetLearning")
            && JS.contains("function resetReading")
            && JS.contains("reset-reading")
    );
    let html = diary_html(&conn);
    assert!(
        html.contains("undoDiary(") || html.contains("diary"),
        "{html}"
    );
}

#[test]
fn t41_design_study_uses_external_js_no_inline_handlers() {
    assert!(!DESIGN_STUDY.contains("onclick"), "no inline handlers");
    assert!(
        !DESIGN_STUDY.contains("<script>"),
        "no inline script blocks"
    );
    // The strict CSP (style-src 'self') silently blocked an inline
    // <style> and the page rendered unstyled; styles and behaviour
    // must both be external assets.
    assert!(!DESIGN_STUDY.contains("<style"), "no inline styles");
    assert!(DESIGN_STUDY.contains("/assets/design.css"));
    assert!(DESIGN_CSS.contains(".opt-a") && DESIGN_CSS.contains(".opt-b"));
    assert!(DESIGN_STUDY.contains("/assets/design.js"));
    assert!(DESIGN_JS.contains("data-action=\"pick\""));
}

#[test]
fn ui_clean_visit_refresh_is_gated_by_window_and_new_stories() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..25 {
        conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES(?1,?2,'s','b','Src','world',?3,10,?4)",
                params![format!("https://ex.com/{i}"), format!("Story {i}"), 1000 + i, 5000],
            )
            .unwrap();
    }
    let sealed_at = 5000;
    assert!(ensure_visit(&conn, sealed_at, 600, false));
    let page1 = visit_page_ids(&active_visit(&conn).unwrap().0, 1);
    // Window passed but the unseen order is unchanged: no new visit.
    assert!(!ensure_visit(&conn, sealed_at + 601, 600, false));
    assert_eq!(visit_page_ids(&active_visit(&conn).unwrap().0, 1), page1);
    // A new story arrives, but the new window has not passed: still frozen.
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES('https://ex.com/new','Breaking new story','s','b','Src','world',9000,100,5001)",
            [],
        )
        .unwrap();
    assert!(!ensure_visit(&conn, sealed_at + 700, 600, false));
    assert_eq!(visit_page_ids(&active_visit(&conn).unwrap().0, 1), page1);
    // Window passed AND the unseen order changed: the clean visit recomposes.
    assert!(ensure_visit(&conn, sealed_at + 1300, 600, false));
    let refreshed = visit_page_ids(&active_visit(&conn).unwrap().0, 1);
    assert_eq!(refreshed.len(), PAGE_SIZE);
    let top: i64 = conn
        .query_row(
            "SELECT id FROM stories ORDER BY significance DESC, published DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(refreshed.contains(&top));
}

#[test]
fn escaping() {
    assert_eq!(esc("<a>\""), "&lt;a&gt;&quot;");
}

#[test]
fn u03_theme_before_paint_and_layout_preserves_anchor() {
    // Boot script is an external /assets/boot.js in <head>, so
    // dark mode applies before first paint on reload (T32).
    let html = page("T", "<p>x</p>");
    assert!(html.find("/assets/boot.js").unwrap() < html.find("/assets/ui.js").unwrap());
    assert!(html.contains("/assets/ui.css"));
    assert!(!html.contains("<style>") && !html.contains("<script>(function()"));
    assert!(layout_script().contains("prefers-color-scheme: dark"));
    // System changes are listened to; layout switches keep the
    // current URL (page + anchor hash) instead of resetting it.
    assert!(JS.contains("addEventListener('change'"));
    assert!(JS.contains("new URL(location.href)"));
    assert!(!JS.contains("' ?layout='") && !JS.contains("'?layout='+"));
    // Both layouts render the same card markup: index only compacts
    // presentation, it does not drop stories or links.
    assert!(CSS.contains("[data-layout=index] .card"));
    assert!(!CSS.contains("[data-layout=index] .card{display:none}"));
}

#[test]
fn u02_fts_search_snippet_escape_and_saved_idempotency() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = Story {
        id: 0,
        url: "https://example.com/1".into(),
        title: "President visit".into(),
        summary: "summary".into(),
        body: "<script>alert(1)</script> president arrived".into(),
        source: "Ex".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &story).unwrap();
    assert_eq!(search_fts(&conn, "president", 10), vec![1]);
    let snip = safe_snippet(
        "<script>alert(1)</script> president arrived",
        &keywords("president"),
        10,
    );
    assert!(
        !snip.contains("<script>"),
        "snippet must be escaped: {snip}"
    );
    assert!(snip.contains("<mark>president</mark>"));
    // Saved ids are primary-keyed: re-saving is a no-op.
    conn.execute(
        "INSERT OR IGNORE INTO saved(story_id,saved_at) VALUES(1,1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT OR IGNORE INTO saved(story_id,saved_at) VALUES(1,2)",
        [],
    )
    .unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM saved", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn safe_snippet_survives_case_folding_length_changes() {
    // Regression: search highlighting used to take a byte offset from the
    // lowercased text and split the ORIGINAL string at it. Unicode
    // case-folding changes byte length (ẞ U+1E9E -> ß U+00DF is 3 -> 2
    // bytes; İ -> i̇ is 2 -> 3), so that offset can land mid-character and
    // panic the request thread. safe_snippet now clamps to char boundaries.
    // ẞẞx lowercases to ßßx; the term "ßx" matches at a lowercase offset
    // that is not a char boundary in the original.
    let text = "grüße ẞẞx straße";
    let terms = keywords("ẞX"); // -> ["ßx"] (3 bytes, survives the len>2 rule)
    assert_eq!(terms, vec!["ßx".to_string()]);
    let snip = safe_snippet(text, &terms, 60);
    // The real assertion is that this returns at all. Body text must survive
    // and highlighting must still work (the marked span is char-aligned).
    assert!(
        snip.contains("ẞ") || snip.contains("ß"),
        "body survives: {snip}"
    );
    assert!(snip.contains("<mark>"), "a span is highlighted: {snip}");
    // A length-INCREASE shape (İ -> i̇) must also not panic, even when the
    // folded term no longer matches and the function falls back to plain text.
    let _ = safe_snippet("İstanbul Ankara", &keywords("ISTANBUL"), 60);
}

#[test]
fn i07_untrusted_story_text_is_escaped() {
    let dirty = "<script>alert(1)</script> & \"quoted\"";
    let out = esc(dirty);
    assert!(!out.contains("<script>"));
    assert!(out.contains("&lt;script&gt;"));
    assert!(out.contains("&amp;") && out.contains("&quot;"));
    // Card and story-page renders both route text through esc().
    assert!(
        card_with(
            &Story {
                id: 1,
                url: "https://ex.com".into(),
                title: "<b>x</b>".into(),
                summary: "<i>s</i>".into(),
                body: String::new(),
                source: "S".into(),
                topic: "t".into(),
                lang: "en".into(),
                published: 0,
                significance: 1,
                independent: 1,
                revision: 1,
                corrected: false
            },
            0,
            false
        )
        .contains("&lt;b&gt;x&lt;/b&gt;")
    );
}

#[test]
fn l01_what_changed_page_lists_diary_and_escapes() {
    let dir = std::env::temp_dir().join(format!("rb-wc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    set_preference(&conn, "ai", 3);
    set_preference(&conn, "<b>math</b>", -1);
    let html = diary_html(&conn);
    assert!(html.contains("What changed"));
    assert!(html.contains("Preference: ai weight 3"));
    assert!(!html.contains("<b>math</b>"), "diary text must be escaped");
    assert!(html.contains("&lt;b&gt;math&lt;/b&gt;"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn u01_sheet_gestures_and_escape_are_wired() {
    assert!(JS.contains("function attachSheetGestures") && JS.contains("function sheetFeedIds"));
    assert!(
        JS.contains("touchstart")
            && JS.contains("touchmove")
            && JS.contains("touchend")
            && JS.contains("dy>80"),
        "swipe-down close is wired"
    );
    assert!(
        JS.contains("axis==='x'") && JS.contains("history.replaceState({sheet:id}"),
        "horizontal swipe replaces the sheet story without stacking history"
    );
    assert!(
        JS.contains("e.target===sh") && JS.contains("closeSheet(true)"),
        "tap on the gutter outside the reader closes"
    );
    assert!(
            JS.contains(
                "if(e.key==='Escape'&&sh){e.preventDefault();closeSheet(true);return;}if(sh||help)return;"
            ),
            "Escape closes the sheet before modal shortcut blocking"
        );
    assert!(CSS.contains("#sheet.dragging"));
}

#[test]
fn e03_feed_cards_have_per_story_listen_with_resume() {
    assert!(JS.contains("function speakStory(id"));
    assert!(JS.contains("'rb-listen-'+id"));
    assert!(JS.contains("fetch('/api/listen/'+id,{method:'POST'"));
    assert!(
        JS.contains("function initInfiniteFeed")
            && JS.contains("feed-sentinel")
            && JS.contains("a.next")
            && JS.contains("function observeSeenCards")
            && JS.contains("/api/seen")
            && JS.contains("threshold:0.5")
            && CSS.contains("#feed-sentinel")
    );
    assert!(
        JS.contains("function renderListenPanel")
            && JS.contains("function speakSegment")
            && JS.contains("data-action=\"listen-jump\"")
            && JS.contains("data-action=\"listen-stop\"")
    );
    assert!(
        CSS.contains("#listen-panel")
            && CSS.contains(".listen-seg.current")
            && CSS.contains("flex:0 0 auto"),
        "listen segments must not shrink and overlap when sentences wrap"
    );
    let s = Story {
        id: 7,
        url: "https://ex.com".into(),
        title: "T".into(),
        summary: "S".into(),
        body: String::new(),
        source: "Src".into(),
        topic: "t".into(),
        lang: "en".into(),
        published: 0,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    assert!(card_with(&s, 0, false).contains("data-action=\"listen\" data-id=\"7\""));
}

#[test]
fn topic_browse_lists_one_topic_in_learned_order() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let seed = |url: &str, title: &str, topic: &str, sig: i64, pub_: i64| {
        conn.execute(
                "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES(?1,?2,'S',?3,?4,?5,?6,1)",
                params![url, title, format!("body for {title}"), topic, pub_, sig],
            )
            .unwrap();
    };
    seed("https://ex.com/w1", "World one", "world", 5, 100);
    seed("https://ex.com/w2", "World two", "world", 1, 200);
    seed("https://ex.com/m1", "Math one", "math", 3, 300);
    let tiles = topic_tiles(&conn);
    let counts: Vec<(String, i64)> = tiles.iter().map(|(t, n, _, _)| (t.clone(), *n)).collect();
    assert_eq!(
        counts,
        vec![("world".to_string(), 2), ("math".to_string(), 1)]
    );
    let world = topic_feed_html(&conn, "world", 1, 0);
    assert!(world.contains("World one") && world.contains("World two"));
    assert!(!world.contains("Math one"), "other topics stay out");
    // Learned order: higher significance first.
    let p1 = world.find("World one").unwrap();
    let p2 = world.find("World two").unwrap();
    assert!(p1 < p2);
    assert!(world.contains("2 stories"));
    let math = topic_feed_html(&conn, "math", 1, 0);
    assert!(math.contains("Math one") && !math.contains("World one"));
    assert!(math.contains("1 story "), "singular reads right");
    let none = topic_feed_html(&conn, "sports", 1, 0);
    assert!(none.contains("No stories tagged sports"), "{none}");
    // hrefs percent-encode; the title is escaped.
    assert_eq!(url_encode("a b/c"), "a%20b%2Fc");
}

#[test]
fn topic_tiles_carry_count_and_newest_headline() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let seed = |url: &str, title: &str, topic: &str, pub_: i64| {
        conn.execute(
                "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES(?1,?2,'S',?3,?4,?5,1,1)",
                params![url, title, format!("body for {title}"), topic, pub_],
            )
            .unwrap();
    };
    seed("https://ex.com/w1", "World one", "world", 100);
    seed("https://ex.com/w2", "World two", "world", 200);
    seed("https://ex.com/m1", "Math one", "math", 300);
    let tiles = topic_tiles(&conn);
    assert_eq!(tiles.len(), 2, "two topics");
    // Ordered by count desc: world (2) before math (1).
    assert_eq!(tiles[0].0, "world");
    assert_eq!(tiles[0].1, 2);
    assert_eq!(tiles[0].3, "World two", "newest world headline (pub 200)");
    assert_eq!(tiles[1].0, "math");
    assert_eq!(tiles[1].1, 1);
    assert_eq!(tiles[1].3, "Math one");
    // The latest id points at a real story carrying that title.
    let title: String = conn
        .query_row("SELECT title FROM stories WHERE id=?1", [tiles[0].2], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(title, "World two");
    assert!(tiles[0].2 > 0);
}

#[test]
fn e05_timeline_extracts_dated_sentences_only() {
    let body = "The mayor spoke yesterday. On Dec 2, 2026 the council voted. Markets rose 3 percent. In January the trial begins.";
    let entries = extract_timeline(body);
    assert_eq!(entries.len(), 2);
    assert!(entries[0].contains("Dec 2, 2026"));
    assert!(entries[1].contains("January"));
    assert!(!entries.iter().any(|e| e.contains("yesterday")));
    assert!(timeline_html(body).contains("class=\"timeline\""));
    assert_eq!(timeline_html("No dates here at all."), "");
}

#[test]
fn g31_page_has_skip_link_and_labelled_landmarks() {
    let html = page("T", "<p>x</p>");
    assert!(
        html.contains("class='skip' href='#main'"),
        "skip link present"
    );
    assert!(
        html.contains("<main id=\"main\" tabindex=\"-1\">"),
        "skip target is the main landmark and focusable"
    );
    assert!(html.contains("<nav aria-label=\"Main\">"), "nav labelled");
    let skip_pos = html.find("class='skip'").unwrap();
    let header_pos = html.find("<header>").unwrap();
    assert!(skip_pos < header_pos, "skip link precedes the header");
}

#[test]
fn f11_abbreviations_do_not_split_sentences() {
    // F11: month abbreviations, initials, titles and "No. 5" stay inside
    // the sentence; splitting there left dangling fragments the grounding
    // guard dropped (comparison 812's "(Jan." line).
    let parts =
        split_sentences("On Jan. 24, 2026 the council voted. On Dec. 9, 2026 the budget passed.");
    assert_eq!(parts.len(), 2, "month abbrevs stay put: {parts:?}");
    assert!(parts[0].contains("Jan. 24"));
    assert!(parts[1].contains("Dec. 9"));
    let parts = split_sentences("U.S. officials said the bill passed on Friday.");
    assert_eq!(parts.len(), 1, "initials stay put: {parts:?}");
    assert!(parts[0].contains("U.S. officials"));
    let parts = split_sentences("$1.2 million was spent on the bridge.");
    assert_eq!(parts.len(), 1, "decimal points never split: {parts:?}");
    let parts = split_sentences("Dr. Smith arrived at noon. The vote followed.");
    assert_eq!(
        parts.len(),
        2,
        "titles stay put, real ends split: {parts:?}"
    );
    let parts = split_sentences("e.g. the budget passed.");
    assert_eq!(parts.len(), 1, "e.g. stays put: {parts:?}");
    let parts = split_sentences("The project is scheduled for No. 5 lane.");
    assert_eq!(
        parts.len(),
        1,
        "digit after the period is not an end: {parts:?}"
    );
    // Regression: the dangling "(Jan." fragment is gone; the sentence
    // survives whole and stays guard-eligible.
    let parts = split_sentences("The plan was filed (Jan. 24, 2026) and approved.");
    assert_eq!(parts.len(), 1, "no dangling fragment: {parts:?}");
    assert!(parts[0].contains("(Jan. 24, 2026)"));
}

#[test]
fn ui_ask_and_research_are_cancellable_client_side() {
    // improvements.md follow-up: the vacuous E02 cancellation test was
    // removed in G19. This checks the shipped bundle carries real
    // AbortController wiring: one in-flight ask and one research poll at
    // a time, aborted by a new question, a new research run or a closed
    // sheet. The server's bounded work is unchanged; this only stops the
    // client waiting for or rendering stale responses.
    assert!(JS.contains("function rbAbortAsk") && JS.contains("function rbAbortRes"));
    // T87 added a third ask call site (the streamed one), so the count is
    // 5: sheet ask, page ask, streamed ask, and the two research polls.
    assert_eq!(
        JS.matches("new AbortController").count(),
        5,
        "sheet+page+streamed ask and research each own one controller"
    );
    assert!(
        JS.matches("signal:rbAskAc.signal").count() >= 2,
        "both ask call sites pass the signal"
    );
    assert!(
        JS.matches("fetch('/api/research/'+id,{signal:rbResAc.signal})")
            .count()
            >= 2,
        "both research poll loops pass the signal"
    );
    assert!(
        JS.contains("rbAbortAsk();rbAbortRes();"),
        "closing the sheet aborts both in-flight requests"
    );
    assert!(JS.contains("function rbAborted") && JS.contains("AbortError"));
    // A non-answer response (e.g. the 400 for an overlong question) must
    // show the server's message, not render "undefined" as the answer.
    assert!(
        JS.matches("if(!d.answer){a.textContent=d.error||'Could not ask right now.';return;}")
            .count()
            >= 2,
        "both ask call sites show the server error on a non-answer response"
    );
    // A research poll that returns status "none" (job permanently failed or
    // story gone) must stop and say so, not keep polling and then claim
    // "Still researching" while nothing is running.
    assert!(
        JS.matches(
            "if(d.status==='none'){el.textContent='No research result for this story.';return;}"
        )
        .count()
            >= 2,
        "both research poll loops treat a terminal 'none' as finished"
    );
}

#[test]
fn ui_sheet_getting_back_gestures_are_in_the_bundle() {
    // ui.md §6: "Getting back is sacred" — the back button, Escape, a
    // swipe down and a tap outside all close the sheet, and left/right
    // swipes move to the next/previous story. The 2026-12-30 static
    // review listed these as absent; they are wired in 35-sheet.js and
    // 60-listeners.js. This pins the wiring in the shipped bundle so a
    // refactor cannot silently drop it.
    assert!(
        JS.contains("attachSheetGestures(sh)"),
        "gestures attach when the sheet opens"
    );
    assert!(
        JS.contains("if(axis==='y'&&st<=0&&dy>0)"),
        "swipe-down drags the sheet only at the top of its scroll"
    );
    assert!(
        JS.contains("if(dy>80){closeSheet(true);return;}"),
        "a downward swipe past the threshold closes"
    );
    assert!(
        JS.contains("if(e.target===sh)closeSheet(true);"),
        "a tap outside the reader closes"
    );
    assert!(
        JS.contains(
            "var n=i+(dx<0?1:-1);if(n>=0&&n<ids.length){openSheet(null,ids[n],null,true);}"
        ),
        "left/right swipes move to the next/previous story"
    );
    assert!(
        JS.contains("if(e.key==='Escape'&&sh){e.preventDefault();closeSheet(true);return;}"),
        "Escape closes the sheet"
    );
    assert!(
        JS.contains("window.addEventListener('popstate'"),
        "the back button closes the sheet"
    );
    assert!(
        JS.contains("prefers-reduced-motion"),
        "the drag animation respects reduced motion"
    );
}

#[test]
fn ui_sheet_open_original_checks_url_scheme() {
    // The sheet's "Open original" must only link http(s) URLs, mirroring
    // the server-side is_linkable_url gate (render.rs). A javascript:
    // feed URL must not become a live link in the mobile sheet; the helper
    // and the gate ship in the bundle so a refactor cannot drop them.
    assert!(
        JS.contains("function isLinkableUrl"),
        "the scheme helper ships in the bundle"
    );
    assert!(
        JS.contains("isLinkableUrl(d.url)?"),
        "the sheet gates Open original on the URL scheme"
    );
}

#[test]
fn ui_research_sheet_surfaces_a_refused_post() {
    // The research POST can be refused (429 rate limit, 404 unknown story).
    // The sheet must surface the server's error instead of polling for 25 s
    // and then claiming "no research result" for a job that never queued.
    assert!(
        JS.contains(
            "if(!pr.ok){var pd=await pr.json().catch(function(){return{};});el.textContent=pd.error||'Could not start research.';return;}"
        ),
        "a refused research POST shows the error immediately"
    );
}

#[test]
fn sources_html_renders_multibyte_error_reason_without_panic() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // T65: 31 ASCII bytes followed by 60 three-byte characters. The reason is
    // 91 chars / 211 bytes, so both the old byte-length check and the new
    // char-count check truncate it — but byte 90 lands inside a three-byte
    // character, so the old `&reason[..90]` byte slice panicked. The
    // char-boundary-safe truncation must render it without panicking.
    let mut reason = "a".repeat(31);
    reason.push_str(&"中".repeat(60));
    conn.execute(
        "INSERT INTO sources(name,url,topic,enabled,last_status,last_checked,fail_count) VALUES('Multi','https://multi.example/f.xml','world',1,?1,?2,3)",
        params![format!("error:{reason}"), now() - 60],
    )
    .unwrap();
    let html = sources_html(&conn);
    assert!(
        html.contains('…'),
        "the over-long reason is truncated with an ellipsis"
    );
    assert!(
        html.contains(&"a".repeat(31)),
        "the leading ASCII chars survive the truncation"
    );
}

/// T79: a card builder for the feed-form unit tests.
fn t79_card_story(id: i64, body: &str, significance: i64) -> Story {
    Story {
        id,
        url: format!("https://t79.example/{id}"),
        title: format!("T79 story {id}"),
        summary: "A stored summary for the lede.".into(),
        body: body.to_string(),
        source: "Fixture Wire (synthetic)".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1_735_600_000,
        significance,
        independent: 1,
        revision: 1,
        corrected: false,
    }
}

/// T79: the four feed forms, each deterministic from stored fields only.
/// Lead wins at i == 0; a thin low-significance story is Brief (no lede);
/// a story whose reading time reaches 8 minutes is Long (a quiet "N min"
/// meta item); everything else is Standard.
#[test]
fn t79_card_form_all_four_branches() {
    // Lead: position decides, not the fields.
    let lead_story = t79_card_story(1, &"x".repeat(500), 50);
    assert_eq!(card_form(&lead_story, true, true), Some("lead"));
    let lead = card_inner(
        &lead_story,
        0,
        true,
        false,
        None,
        false,
        card_form(&lead_story, true, true),
    );
    assert!(lead.contains("data-form=\"lead\""), "{lead}");
    assert!(lead.contains("class=\"card lead\""), "{lead}");
    // Brief: body under 160 chars and significance under 20, no lede.
    let brief_story = t79_card_story(2, &"x".repeat(159), 19);
    assert_eq!(card_form(&brief_story, false, true), Some("brief"));
    let brief = card_inner(
        &brief_story,
        0,
        false,
        false,
        None,
        false,
        card_form(&brief_story, false, true),
    );
    assert!(brief.contains("data-form=\"brief\""), "{brief}");
    assert!(
        !brief.contains("<p class=\"lede\">"),
        "a brief card carries no lede: {brief}"
    );
    assert!(brief.contains("Save</button>"), "actions survive: {brief}");
    // Long: reading_time(body) >= 8 (1600 words -> 8 min), quiet "N min".
    let long_story = t79_card_story(3, &"word ".repeat(1600), 50);
    assert_eq!(card_form(&long_story, false, true), Some("long"));
    let long = card_inner(
        &long_story,
        0,
        false,
        false,
        None,
        false,
        card_form(&long_story, false, true),
    );
    assert!(long.contains("data-form=\"long\""), "{long}");
    assert!(long.contains("8 min"), "the quiet reading pace: {long}");
    assert!(
        long.contains("<p class=\"lede\">"),
        "a long card keeps its lede: {long}"
    );
    // Standard: everything else, lede intact, no reading pace.
    let std_story = t79_card_story(4, &"x".repeat(500), 50);
    assert_eq!(card_form(&std_story, false, true), Some("standard"));
    let standard = card_inner(
        &std_story,
        0,
        false,
        false,
        None,
        false,
        card_form(&std_story, false, true),
    );
    assert!(standard.contains("data-form=\"standard\""), "{standard}");
    assert!(standard.contains("<p class=\"lede\">"), "{standard}");
    assert!(!standard.contains(" min"), "no reading pace: {standard}");
}

/// T79: the boundaries the card pins: 160 chars and significance 20 stop
/// the Brief branch, 1500 words (8 min) start the Long branch, and the
/// flag-off rendering carries no data-form attribute at all.
#[test]
fn t79_card_form_boundaries_and_flag_off() {
    // 160 chars: not Brief. 10 chars but significance 20: not Brief
    // either (both conditions required).
    let not_brief_chars = t79_card_story(1, &"x".repeat(160), 19);
    assert_eq!(card_form(&not_brief_chars, false, true), Some("standard"));
    let not_brief_sig = t79_card_story(2, &"x".repeat(10), 20);
    assert_eq!(card_form(&not_brief_sig, false, true), Some("standard"));
    // 1499 words -> 7 min: not Long. 1500 words -> 8 min: Long.
    let not_long = t79_card_story(3, &"word ".repeat(1499), 50);
    assert_eq!(card_form(&not_long, false, true), Some("standard"));
    let long = t79_card_story(4, &"word ".repeat(1500), 50);
    assert_eq!(card_form(&long, false, true), Some("long"));
    // Flag off: no form at all, even for a thin story that would be
    // Brief with the flag on.
    let thin = t79_card_story(5, &"x".repeat(10), 1);
    assert_eq!(card_form(&thin, false, false), None);
    let off = card_inner(&thin, 0, false, false, None, false, None);
    assert!(
        !off.contains("data-form"),
        "flag off adds no attribute: {off}"
    );
    assert!(
        off.contains("<p class=\"lede\">"),
        "flag off keeps the lede: {off}"
    );
    // Determinism: the same stored fields always render the same form.
    let again = card_form(&thin, false, true);
    let twice = card_form(&thin, false, true);
    assert_eq!(again, twice, "the form is deterministic");
    assert_eq!(again, Some("brief"));
}

/// T80: the two-picture rhythm rule. After the pass, no three licensed
/// pictures stand in a row; the pass only demotes (true -> false), keeps as
/// many pictures as it can by restarting the run after each demotion, and
/// is deterministic.
#[test]
fn t80_picture_rhythm_two_consecutive_max() {
    // A stack of six pictures settles into picture-picture-break twice.
    let mut flags = vec![true; 6];
    picture_rhythm(&mut flags);
    assert_eq!(flags, vec![true, true, false, true, true, false]);
    // The invariant: never three consecutive pictures.
    let mut run = 0;
    for f in &flags {
        run = if *f { run + 1 } else { 0 };
        assert!(run <= 2, "three pictures in a row survived: {flags:?}");
    }
    // Fewer than three pictures: untouched.
    let mut two = vec![true, true];
    picture_rhythm(&mut two);
    assert_eq!(two, vec![true, true]);
    // A picture break resets the run, so a later pair still stands.
    let mut spaced = vec![true, true, false, true, true];
    picture_rhythm(&mut spaced);
    assert_eq!(spaced, vec![true, true, false, true, true]);
    // Only demotions: a plain card is never promoted to a picture.
    let mut mixed = vec![false, true, false, false, true, true, true];
    picture_rhythm(&mut mixed);
    assert_eq!(mixed, vec![false, true, false, false, true, true, false]);
    // Empty and all-plain inputs are no-ops.
    let mut empty: Vec<bool> = Vec::new();
    picture_rhythm(&mut empty);
    assert_eq!(empty.len(), 0);
    let mut plain = vec![false, false, false];
    picture_rhythm(&mut plain);
    assert_eq!(plain, vec![false, false, false]);
    // Determinism: the same input always yields the same output.
    let mut a = vec![true; 5];
    let mut b = vec![true; 5];
    picture_rhythm(&mut a);
    picture_rhythm(&mut b);
    assert_eq!(a, b);
}

/// T81: with the quiet marker on, the first earlier-day group after today
/// reads "Earlier than this morning" instead of the bare label, exactly
/// once; later days keep their normal labels; the flag-off rendering is
/// unchanged; and an infinite-scroll page that starts already-earlier does
/// not add a second marker.
#[test]
fn t81_quiet_marker_first_earlier_day() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = |id: i64, published: i64| Story {
        id,
        url: format!("https://8.8.8.8/t81/{id}"),
        title: format!("Story {id}"),
        summary: "A summary.".into(),
        body: "Body text.".into(),
        source: "Fixture Wire (synthetic)".into(),
        topic: "world".into(),
        lang: "en".into(),
        published,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let ref_day = 20_817; // 2026-12-30, the visit's frozen day.
    let noon = |day: i64| day * 86_400 + 12 * 3600;
    let stories = vec![
        story(1, noon(ref_day)),
        story(2, noon(ref_day)),
        story(3, noon(ref_day - 1)), // the first earlier day
        story(4, noon(ref_day - 1)),
        story(5, noon(20_810)), // an even earlier day, keeps its label
    ];
    // Flag on: today stays "Today", the first earlier day is quiet, the
    // older day keeps its weekday label, and there is exactly one marker.
    let html = render_feed_cards(&conn, &stories, 0, ref_day, None, true);
    assert_eq!(
        html.matches("Earlier than this morning").count(),
        1,
        "exactly one quiet marker: {html}"
    );
    assert!(html.contains(">Today<"), "today keeps its label");
    assert!(
        !html.contains(">Yesterday<"),
        "the first earlier day replaces Yesterday: {html}"
    );
    assert!(
        html.contains(">Wednesday, Dec 23<"),
        "a later earlier day keeps its weekday label: {html}"
    );
    // Flag off: the legacy labels, no quiet marker.
    let off = render_feed_cards(&conn, &stories, 0, ref_day, None, false);
    assert!(off.contains(">Yesterday<"), "flag off keeps Yesterday");
    assert!(
        !off.contains("Earlier than this morning"),
        "flag off adds no quiet marker"
    );
    // Infinite scroll: a page that starts already-earlier (prev < ref_day)
    // sees no crossing, so it adds no second quiet marker.
    let older = vec![story(5, noon(20_810))];
    let p2 = render_feed_cards(&conn, &older, 0, ref_day, Some(ref_day - 1), true);
    assert!(
        !p2.contains("Earlier than this morning"),
        "an already-earlier page adds no marker: {p2}"
    );
    assert!(p2.contains(">Wednesday, Dec 23<"), "{p2}");
    // A page whose previous day was today does carry the crossing marker.
    let first_earlier = vec![story(3, noon(ref_day - 1))];
    let p2b = render_feed_cards(&conn, &first_earlier, 0, ref_day, Some(ref_day), true);
    assert_eq!(
        p2b.matches("Earlier than this morning").count(),
        1,
        "the crossing page carries the marker: {p2b}"
    );
}

/// T81: the learned order is significance-first, so days step back and
/// forth. The quiet marker still fires only on the first crossing out of
/// today; later crossings keep their bare labels.
#[test]
fn t81_quiet_marker_fires_once_on_non_monotonic_order() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = |id: i64, published: i64| Story {
        id,
        url: format!("https://8.8.8.8/t81b/{id}"),
        title: format!("Story {id}"),
        summary: "A summary.".into(),
        body: "Body text.".into(),
        source: "Fixture Wire (synthetic)".into(),
        topic: "world".into(),
        lang: "en".into(),
        published,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let ref_day = 20_817;
    let noon = |day: i64| day * 86_400 + 12 * 3600;
    // today, an older day, today again, then yesterday: two downward
    // crossings, but only the first becomes the quiet marker.
    let stories = vec![
        story(1, noon(ref_day)),
        story(2, noon(20_810)),
        story(3, noon(ref_day)),
        story(4, noon(ref_day - 1)),
    ];
    let html = render_feed_cards(&conn, &stories, 0, ref_day, None, true);
    assert_eq!(
        html.matches("Earlier than this morning").count(),
        1,
        "the quiet marker fires once even when days step back: {html}"
    );
    assert!(
        html.contains(">Yesterday<"),
        "the later crossing stays bare"
    );
}

/// T83: the gist paragraph carries the two-voice marker. With the flag
/// on, the generated body is tagged data-voice="system" (the sans voice);
/// with the flag off the markup is byte-identical, so the computed-font
/// split has exactly one source of difference and nothing else moves.
#[test]
fn t83_gist_paragraph_carries_system_voice() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
         VALUES(9201,'https://8.8.8.8/t83/1','T83 harvest story','A stored summary.','Body text.','Fixture Wire (synthetic)','world','en',1735600000,50,1,1,0)",
        [],
    )
    .unwrap();
    let s = get_story(&conn, 9201).unwrap();
    store_summary(
        &conn,
        9201,
        1,
        "A grounded gist sentence.",
        "strata-test",
        "[]",
    );
    let on = gist_html(&conn, &s, true);
    assert!(
        on.contains("<p class=\"gist-body\" data-voice=\"system\">"),
        "the gist paragraph is marked system: {on}"
    );
    let off = gist_html(&conn, &s, false);
    assert!(
        !off.contains("data-voice"),
        "flag off leaves the markup unchanged: {off}"
    );
    assert_eq!(
        on.replace(" data-voice=\"system\"", ""),
        off,
        "the flag only adds the attribute"
    );
}

/// T85: the code-drawn charts. Every rendered value traces to a validated
/// sentence (the screen-reader text version lists each one), bars start at
/// the zero baseline and are labelled directly, the unit and source are
/// stated, and there is no script, no legend and no hue coding (one accent
/// fill). Rows with an empty sentence are never drawn.
#[test]
fn t85_charts_draw_from_validated_spec() {
    let spec = vec![
        SpecFigure {
            kind: "bars".into(),
            label: "Harvest yields".into(),
            value: "12".into(),
            unit: "percent".into(),
            sentence: "Harvest yields rose 12 percent to 4.5 million tons.".into(),
        },
        SpecFigure {
            kind: "bars".into(),
            label: "Festival crowds".into(),
            value: "4.5".into(),
            unit: "million".into(),
            sentence: "Festival crowds reached 4.5 million in the valley.".into(),
        },
        SpecFigure {
            kind: "timeline".into(),
            label: "ceasefire".into(),
            value: "March 3".into(),
            unit: String::new(),
            sentence: "The ceasefire began on March 3 in the valley.".into(),
        },
    ];
    let html = charts_from_spec(&spec);
    // Both chart kinds render as inline SVG with a role and a kind hook.
    assert_eq!(html.matches("<svg role=\"img\"").count(), 2, "{html}");
    assert!(html.contains("data-chart=\"bars\""), "{html}");
    assert!(html.contains("data-chart=\"timeline\""), "{html}");
    // Bars start at the zero baseline: every rect sits at the baseline x
    // that the drawn baseline line marks.
    let baseline = html
        .split("<line x1=\"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .unwrap_or("");
    assert!(!baseline.is_empty(), "a zero baseline is drawn: {html}");
    assert!(
        html.contains(&format!("<rect x=\"{baseline}\"")),
        "bars start at the zero baseline: {html}"
    );
    // Labels and values are drawn directly (text elements), the unit is
    // stated in the caption, and the sr-only version lists every sentence.
    assert!(
        html.contains("class=\"chart-label\">Harvest yields"),
        "{html}"
    );
    assert!(html.contains("class=\"chart-value\">12 percent"), "{html}");
    assert!(
        html.contains("Unit: percent."),
        "the unit is stated: {html}"
    );
    assert!(
        html.contains("Harvest yields rose 12 percent to 4.5 million tons."),
        "the source sentence is in the text version: {html}"
    );
    assert!(
        html.contains("The ceasefire began on March 3 in the valley."),
        "the timeline sentence is in the text version: {html}"
    );
    // No script, no legend, no hue coding: the only fills are the accent
    // and the neutral line token.
    assert!(!html.contains("<script"), "no script in a chart: {html}");
    assert!(!html.contains("legend"), "no legend: {html}");
    let fills: Vec<&str> = html
        .match_indices("fill=\"")
        .map(|(i, _)| {
            let rest = &html[i + 6..];
            &rest[..rest.find('"').unwrap()]
        })
        .collect();
    assert!(
        fills
            .iter()
            .all(|f| *f == "var(--accent)" || *f == "var(--line)"),
        "no hue coding, only accent+line: {fills:?}"
    );
    // A row with an empty sentence cannot trace to a validated sentence,
    // so it is never drawn.
    let ungrounded = vec![SpecFigure {
        kind: "bars".into(),
        label: "Ghost".into(),
        value: "7".into(),
        unit: String::new(),
        sentence: "   ".into(),
    }];
    assert!(
        charts_from_spec(&ungrounded).is_empty(),
        "an empty-sentence row is not drawn"
    );
}

/// T85: with no stored spec the story page keeps the typed-sentence
/// figure fallback (never an empty chart, never a promise).
#[test]
fn t85_figures_fall_back_to_typed_sentences_without_spec() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let s = Story {
        id: 1,
        url: "https://example.invalid/1".into(),
        title: "T".into(),
        summary: "Output hit 55 percent.".into(),
        body: "Sales rose $1.2 million last year.".into(),
        source: "s".into(),
        topic: "t".into(),
        lang: "en".into(),
        published: 0,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let html = figures_html_for_story(&conn, &s);
    assert!(
        html.contains("class=\"figure\""),
        "the typed-sentence fallback renders: {html}"
    );
    assert!(!html.contains("<svg"), "no chart without a spec: {html}");
}

fn t93_conn() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn
}

fn t93_story(id: i64, topic: &str, significance: i64, independent: i64) -> Story {
    Story {
        id,
        url: format!("https://e/{id}"),
        title: "T93 story".to_string(),
        summary: "s".to_string(),
        body: "b".to_string(),
        source: "Src".to_string(),
        topic: topic.to_string(),
        lang: "en".to_string(),
        published: 1,
        significance,
        independent,
        revision: 1,
        corrected: false,
    }
}

fn t93_seed(conn: &Connection, id: i64, topic: &str, significance: i64, independent: i64) {
    conn.execute(
        "INSERT INTO stories(id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) \
         VALUES(?1,'https://e/x','T','s','b','Src',?2,'en',1,?3,?4,1,0)",
        rusqlite::params![id, topic, significance, independent],
    )
    .unwrap();
}

/// T93: the explicit-preference line appears with its diary source, the
/// significance stays a sentence (no raw score), and identical inputs
/// produce identical text.
#[test]
fn t93_why_structured_explicit_preference_and_no_score() {
    let conn = t93_conn();
    t93_seed(&conn, 1, "world", 85, 1);
    conn.execute(
        "INSERT INTO preferences(topic,weight,updated) VALUES('world',2,1)",
        [],
    )
    .unwrap();
    let s = t93_story(1, "world", 85, 1);
    let lines = why_structured(&conn, &s, &[], None);
    assert!(
        lines[0].contains("major coverage"),
        "significance stays a sentence: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("you chose yourself") && l.contains("diary")),
        "explicit line with diary source: {lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.contains("85")),
        "no raw significance score: {lines:?}"
    );
    assert_eq!(lines, why_structured(&conn, &s, &[], None), "deterministic");
}

/// T93: the learned-delta line carries the feedback count and the net
/// sign; an explicit choice never appears when there is none.
#[test]
fn t93_why_structured_learned_delta_counts_feedback() {
    let conn = t93_conn();
    t93_seed(&conn, 1, "world", 50, 0);
    for kind in ["useful", "useful", "not-useful"] {
        conn.execute(
            "INSERT INTO feedback(story_id,kind,created) VALUES(1,?1,1)",
            [kind],
        )
        .unwrap();
    }
    let s = t93_story(1, "world", 50, 0);
    let lines = why_structured(&conn, &s, &[], None);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("3 feedback signals") && l.contains("net +1")),
        "learned delta with counts: {lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.contains("chose yourself")),
        "no explicit line without a preference: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("independence is uncertain")),
        "independence status line: {lines:?}"
    );
}

/// T93: the gravity/adjacency move sentence is appended last (and only
/// with one), and the dedupe grouping line counts the related versions.
#[test]
fn t93_why_structured_cluster_move_appends_sentence() {
    let conn = t93_conn();
    t93_seed(&conn, 1, "world", 80, 1);
    let s = t93_story(1, "world", 80, 1);
    let base = why_structured(&conn, &s, &[], None);
    let sentence = "Moved down: two grave stories in a row.";
    let with = why_structured(&conn, &s, &[], Some(sentence));
    assert_eq!(with.len(), base.len() + 1);
    assert_eq!(with.last().unwrap(), sentence);
    let rel = vec![t93_story(2, "world", 75, 1)];
    let grouped = why_structured(&conn, &s, &rel, None);
    assert!(
        grouped
            .iter()
            .any(|l| l.contains("1 other stored version of the same event")),
        "grouping line: {grouped:?}"
    );
}

/// T96: the phone headline rule is pinned. Inside the 700px breakpoint the
/// rb-mh body (flag on) wraps headlines naturally with `pretty` as a
/// progressive enhancement (Firefox drops the second declaration and keeps
/// `wrap`); outside it the base `text-wrap:balance` on `.card h2` stays, so
/// desktop keeps the design study's balanced wrapping.
#[test]
fn t96_mobile_headline_css_rule() {
    let css = rainbow_ui::CSS;
    assert!(
        css.contains("@media(max-width:700px){.rb-mh .card h2{text-wrap:wrap;text-wrap:pretty}}"),
        "the phone headline rule must pin wrap with a pretty enhancement"
    );
    assert!(
        css.contains("text-wrap:balance"),
        "desktop keeps balanced wrapping"
    );
}
