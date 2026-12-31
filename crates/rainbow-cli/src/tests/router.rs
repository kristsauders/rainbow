//! router area tests, moved verbatim from the inline module in
//! main.rs (G19 step 1).
use super::*;
use rainbow_fetch::{header_value, resolve_location, unique_temp_header};
use rainbow_store::SCHEMA;

#[test]
fn x01_cross_device_anchor_resolves_same_story() {
    // Cross-device anchor: the same story ID resolves to the same
    // sealed page regardless of which device makes the request.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/42','T','world',1,1)",
            [],
        ).unwrap();
    let story_id = conn.last_insert_rowid();

    // Create the active visit containing this story.
    start_visit(&conn, &[story_id], 1);

    // Both devices resolve the same anchor against the visit ordering.
    let visit = active_visit(&conn).unwrap().0;
    let page1 = anchor_page(&visit, story_id);
    let page2 = anchor_page(&visit, story_id);
    assert_eq!(page1, Some(1));
    assert_eq!(page2, Some(1));
    assert_eq!(page1, page2);
}

#[test]
fn g18_quick_check_gates_healthy_and_rejects_garbage() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    assert!(quick_check_db(&conn).is_ok());
    let dir = std::env::temp_dir().join(format!("rb-g18-qc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let garbage = dir.join("garbage.sqlite3");
    std::fs::write(&garbage, b"definitely not a sqlite database").unwrap();
    let conn = Connection::open(&garbage).unwrap();
    assert!(quick_check_db(&conn).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn health_checks_clean_database_reports_no_issues() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    conn.execute(
            "INSERT INTO sources(name,url,enabled,last_checked,last_status,fail_count) VALUES('good','https://a',1,?1,'ok',0)",
            params![now],
        ).unwrap();
    // A never-fetched fixture source must NOT be flagged: it is synthetic
    // and never meant to be fetched.
    conn.execute(
            "INSERT INTO sources(name,url,enabled,last_checked,last_status,fail_count) VALUES('Fixture Wire (synthetic)','https://fixture.rainbow.local/feed.xml',1,0,'',0)",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://e','t','world',1,?1)",
            params![now - 60],
        ).unwrap();
    let issues = health_checks(&conn, now);
    // G18 changed the fresh-home contract: the only acceptable issue on
    // a brand-new home is the missing-backup warning (a new install
    // should warn until its first backup). Everything else stays clean.
    let non_backup: Vec<_> = issues.iter().filter(|i| i.area != "backup").collect();
    assert!(
        non_backup.is_empty(),
        "fresh healthy state has no non-backup issues (fixture excluded): {:?}",
        non_backup
            .iter()
            .map(|i| (&i.area, &i.message))
            .collect::<Vec<_>>()
    );
    assert!(
        issues
            .iter()
            .any(|i| i.area == "backup" && i.severity == "warn"),
        "fresh home warns about the missing backup"
    );
}

#[test]
fn e02_ask_abstains_on_weak_match() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let body = "The river rose two metres overnight. Flood waters reached the town centre by dawn.";
    // Term-bearing sentence wins over the first sentence.
    assert_eq!(
        best_sentence(body, &["flood".to_string(), "town".to_string()]).as_deref(),
        Some("Flood waters reached the town centre by dawn")
    );
    // No term-bearing sentence -> None, so ask() abstains.
    assert!(best_sentence(body, &["zebra".to_string()]).is_none());
    assert!(best_sentence(body, &["river".to_string()]).is_some());
}

#[test]
fn u01_index_compact_and_anchor_focus_restore() {
    assert!(CSS.contains("[data-layout=index] .lede{display:none}"));
    assert!(
        !card_with(
            &Story {
                id: 1,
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
                revision: 3,
                corrected: false,
            },
            0,
            false
        )
        .contains("why"),
        "cards must not repeat the Why sentence"
    );
    assert!(JS.contains("location.hash"));
    assert!(CSS.contains("[data-layout=dark]") || CSS.contains("[data-theme=dark]"));
}

#[test]
fn i06_sealed_page_is_immutable_and_anchor_resolves() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let many: Vec<i64> = (1..=21).collect();
    start_visit(&conn, &many, 42);
    let visit = active_visit(&conn).unwrap().0;
    assert_eq!(anchor_page(&visit, 21), Some(2));
    assert_eq!(visit_page_ids(&visit, 2), vec![21]);
    // The frozen visit persists and is not changed by a read inside the
    // refresh window; the page slice stays the same.
    mark_read(&conn, 1, 1, 100);
    assert!(!ensure_visit(&conn, 200, 600, false));
    assert_eq!(visit_page_ids(&active_visit(&conn).unwrap().0, 1)[0], 1);
}

#[test]
fn t21_source_health_backoff_grows_and_resets_when_healthy() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO sources(name,url,topic) VALUES('S','https://ex.com/feed','world')",
        [],
    )
    .unwrap();
    record_source_health(&conn, "https://ex.com/feed", "error: timeout", "", "");
    let (f1, r1): (i64, i64) = conn
        .query_row(
            "SELECT fail_count,next_retry FROM sources WHERE url='https://ex.com/feed'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(f1, 1);
    assert!(r1 >= now() + 299);
    record_source_health(&conn, "https://ex.com/feed", "error: timeout", "", "");
    let (f2, r2): (i64, i64) = conn
        .query_row(
            "SELECT fail_count,next_retry FROM sources WHERE url='https://ex.com/feed'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(f2, 2);
    assert!(r2 > r1, "second failure backs off longer");
    record_source_health(&conn, "https://ex.com/feed", "ok", "etag", "");
    let (f3, r3): (i64, i64) = conn
        .query_row(
            "SELECT fail_count,next_retry FROM sources WHERE url='https://ex.com/feed'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((f3, r3), (0, 0));
}

#[test]
fn t22_temp_header_paths_are_unique_and_404_page_is_friendly() {
    let a = unique_temp_header("headers", 0);
    let b = unique_temp_header("headers", 0);
    assert_ne!(a, b);
    assert!(a.to_string_lossy().contains("rainbow-headers-"));
    let html = page("Not found", "<p>x</p>");
    assert!(html.contains("Not found"));
    assert!(
        !std::fs::read_to_string("README.md")
            .unwrap_or_default()
            .contains("crates are placeholders")
    );
}

#[test]
fn t14_default_config_offers_local_model_and_tasks_report_strategy() {
    assert!(DEFAULT_CONFIG_TEMPLATE.contains("[ui]"));
    assert!(DEFAULT_CONFIG_TEMPLATE.contains("# [model.ask]"));
    assert!(DEFAULT_CONFIG_TEMPLATE.contains("http://127.0.0.1:9292/v1"));
    // Uncommenting the example parses as a valid local provider config.
    let text =
        "[agent]\nask.strategy = \"model\"\n[model.ask]\nendpoint = \"http://127.0.0.1:9292/v1\"\n";
    let (entries, unknown) = parse_config(text);
    assert!(unknown.is_empty(), "unknown: {unknown:?}");
    assert!(provider_available(&entries, "ask"));
    assert!(provider_available(&entries, "ask") && strategy_for(&entries, "ask") == "model");
    assert_eq!(strategy_for(&entries, "research"), "extractive");
    assert!(prompt_for("figures").is_some());
    // A remote endpoint is never reported as an available model provider.
    let (remote, _) = parse_config(
        "[agent]\nask.strategy = \"model\"\n[model.ask]\nendpoint = \"https://api.example.com/v1\"\n",
    );
    assert!(!provider_available(&remote, "ask"));
}

#[test]
fn g16_visit_since_anchored_to_previous_visit() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // First visit: no previous visit, so the digest anchor is 0 (hidden).
    start_visit(&conn, &[1, 2], 1000);
    assert_eq!(visit_since(&conn), 0);
    // Recomposing later anchors the digest to the previous visit's
    // created time — "since you were last here".
    start_visit(&conn, &[2, 3], 5000);
    assert_eq!(visit_since(&conn), 1000);
    // The anchor tracks the immediately previous visit only.
    start_visit(&conn, &[3], 9000);
    assert_eq!(visit_since(&conn), 5000);
    // A plain created bump (no recomposition) leaves the anchor alone.
    conn.execute("UPDATE feed_visit SET created=9500 WHERE singleton=1", [])
        .unwrap();
    assert_eq!(visit_since(&conn), 5000);
}

#[test]
fn t09_sources_preferences_pages_and_helpers() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    assert!(add_source_row(&conn, "Example", "https://example.com/feed.xml", "science").unwrap());
    assert!(!add_source_row(&conn, "Example", "https://example.com/feed.xml", "science").unwrap());
    assert!(add_source_row(&conn, "Bad", "http://127.0.0.1/feed.xml", "world").is_err());
    assert!(add_source_row(&conn, "", "https://example.com/x", "world").is_err());
    let id: i64 = conn
        .query_row("SELECT id FROM sources LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert!(toggle_source(&conn, id, Some(false)));
    assert_eq!(
        conn.query_row::<i64, _, _>("SELECT enabled FROM sources WHERE id=?1", [id], |r| r
            .get(0))
            .unwrap(),
        0
    );
    assert!(toggle_source(&conn, id, None));
    assert!(opml_export(&conn).contains("https://example.com/feed.xml"));
    let html = sources_html(&conn);
    assert!(html.contains("Example") && html.contains("not checked yet"));
    assert!(settings_html().contains("Open sources"));
    set_preference(&conn, "science", 3);
    assert!(preferences_html(&conn).contains("weight 3"));
    remove_preference(&conn, "science");
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM preferences", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
    let diary: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM diary WHERE text LIKE 'Preference removed%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(diary, 1);
    assert!(delete_source(&conn, id));
    assert!(!delete_source(&conn, id));
}

#[test]
fn t03_scheduler_config_and_head_refresh_with_anchor_safe_pages() {
    let (enabled, iv, rf) = scheduler_config(&parse_config("").0);
    assert!(enabled && iv == 600 && rf == 0);
    let (top, unknown_top) = parse_config("scheduler.enabled = \"false\"\n");
    assert!(unknown_top.is_empty(), "unknown: {unknown_top:?}");
    assert!(
        !scheduler_config(&top).0,
        "top-level scheduler.enabled is honoured"
    );
    let (entries, unknown) = parse_config(
        "[ingest]\ninterval_secs = \"30\"\nhead_refresh_secs = \"15\"\n[scheduler]\nenabled = \"false\"\n",
    );
    assert!(unknown.is_empty(), "unknown: {unknown:?}");
    let (enabled, iv, rf) = scheduler_config(&entries);
    assert!(!enabled && iv == 30 && rf == 15);
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..25 {
        conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES(?1,?2,'s','b','Src','world',?3,10,?4)",
                params![format!("https://ex.com/{i}"), format!("Story {i}"), 1000 + i, 5000],
            )
            .unwrap();
    }
    assert!(ensure_visit(&conn, 1000, 600, false));
    let first = active_visit(&conn).unwrap();
    let page1 = visit_page_ids(&first.0, 1);
    assert_eq!(page1.len(), PAGE_SIZE);
    // A fresh story arrives inside the refresh window: visit stays frozen.
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES('https://ex.com/new','Breaking new story','s','b','Src','world',2000,100,5001)",
            [],
        )
        .unwrap();
    assert!(!ensure_visit(&conn, 1300, 600, false));
    assert_eq!(visit_page_ids(&active_visit(&conn).unwrap().0, 1), page1);
    // After the window, a clean visit starts a new generation.
    assert!(ensure_visit(&conn, 1601, 600, false));
    let second = active_visit(&conn).unwrap();
    let refreshed = visit_page_ids(&second.0, 1);
    assert_eq!(refreshed.len(), PAGE_SIZE);
    assert!(refreshed.contains(&unseen_ids(&conn)[0]));
    // Pages all slice the same new visit ordering with no duplicates.
    let next_page = visit_page_ids(&second.0, 2);
    assert_eq!(next_page.len(), 6);
    assert!(
        refreshed.iter().all(|id| !next_page.contains(id)),
        "pages of one visit never overlap"
    );
    // Explicit force starts a new visit immediately even inside the window.
    assert!(ensure_visit(&conn, 1602, 9999, true));
    assert_eq!(active_visit(&conn).unwrap().1, 1602);
}

#[test]
fn i01_redirect_resolution_and_header_parsing() {
    assert_eq!(
        resolve_location("https://ex.com/a/b.xml", "https://other.com/f.xml"),
        "https://other.com/f.xml"
    );
    assert_eq!(
        resolve_location("https://ex.com/a/b.xml", "/f.xml"),
        "https://ex.com/f.xml"
    );
    assert_eq!(
        resolve_location("https://ex.com/a/b.xml", "c.xml"),
        "https://ex.com/a/c.xml"
    );
    let h = "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/x\r\nETag: \"v1\"\r\n\r\n";
    assert_eq!(header_value(h, "location"), Some("http://127.0.0.1/x"));
    assert_eq!(header_value(h, "etag"), Some("\"v1\""));
    assert_eq!(header_value(h, "last-modified"), None);
    // A redirect target is a plain URL: check_url blocks private ones,
    // which is what fetch_hop_by_hop runs before each hop.
    assert!(check_url(&resolve_location("https://ex.com/a", "/x")).is_ok());
    assert!(check_url("http://127.0.0.1/x").is_err());
}

#[test]
fn ask_searches_the_full_pool_and_ranks_on_content_keywords() {
    // Regression (docs/eval-ask-2026-12-30.md): ask() used the
    // feed-display pool, which drops significance-0 stories once >= 5
    // substantive ones exist, and ranked with stopwords. A real
    // answer with significance 0 was never a candidate, and "with"/
    // "the" noise let high-significance distractors win.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..6 {
        insert_story(
            &conn,
            &Story {
                id: 0,
                url: format!("https://ex.com/d{i}"),
                title: format!("General news item {i}"),
                summary: String::new(),
                body: "A general news story with plenty of common words in it the editor saw."
                    .into(),
                source: "T".into(),
                topic: "world".into(),
                lang: "en".into(),
                published: 1,
                significance: 40,
                independent: 1,
                revision: 1,
                corrected: false,
            },
        )
        .unwrap();
    }
    insert_story(
        &conn,
        &Story {
            id: 0,
            url: "https://ex.com/true".into(),
            title: "Registry breach disclosed".into(),
            summary: String::new(),
            body: "The company disclosed a data breach affecting customers.".into(),
            source: "T".into(),
            topic: "tech".into(),
            lang: "en".into(),
            published: 1,
            significance: 0,
            independent: 1,
            revision: 1,
            corrected: false,
        },
    )
    .unwrap();
    // The true story is significance 0, so feed_order would drop it
    // from the display pool; ask must still find it, and the
    // stopword-heavy question must rank on "data"/"breach" only.
    let ans = ask(&conn, "what happened with the data breach");
    let cites = ans
        .get("citations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(cites.len(), 1, "one verified citation: {ans}");
    let sid = cites[0].get("story_id").and_then(Value::as_i64);
    let url = conn
        .query_row::<String, _, _>("SELECT url FROM stories WHERE significance = 0", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(
        url.ends_with("/true"),
        "the significance-0 story must answer: {url}"
    );
    assert_eq!(
        conn.query_row::<i64, _, _>("SELECT id FROM stories WHERE url = ?1", [url], |r| r.get(0))
            .unwrap(),
        sid.unwrap(),
        "citation points at the true story"
    );
}

#[test]
fn seal_page_persists() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    start_visit(&conn, &[1, 2], 42);
    let (ids, created) = active_visit(&conn).unwrap();
    assert_eq!(ids, vec![1, 2]);
    assert_eq!(created, 42);
}

#[test]
fn search_ranked_scores_whole_partition_not_first_slice() {
    // The semantic fallback must consider the whole partition. An
    // earlier cap*4 slice scored only the first 200 index rows, so
    // a match past that was silently dropped once the store grew.
    // 260 vectors; the only matching one sits at the highest
    // story_id. Zero vectors score 0 and are filtered, so the hit
    // can only come from a full scan.
    let dir = std::env::temp_dir().join(format!("rb-scan-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let dim = i64::try_from(EMBEDDING_DIM).unwrap_or(64);
    let zero = vector_to_json(&vec![0.0; EMBEDDING_DIM]);
    for id in 1..=259 {
        conn.execute(
                "INSERT INTO embeddings(model,story_id,revision,vector,dim,created) VALUES(?1,?2,1,?3,?4,1)",
                params![EMBEDDING_MODEL, id, zero, dim],
            )
            .unwrap();
    }
    let match_vec = vector_to_json(&embed_text("quantum computing"));
    conn.execute(
            "INSERT INTO embeddings(model,story_id,revision,vector,dim,created) VALUES(?1,260,1,?2,?3,1)",
            params![EMBEDDING_MODEL, match_vec, dim],
        )
        .unwrap();
    assert_eq!(
        search_ranked(&conn, "quantum computing", EMBEDDING_MODEL, 10),
        vec![260],
        "the match past the old 200-row slice is found"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn i06_sealed_page_is_immutable_and_unsealed_past_end_not_sealed() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    start_visit(&conn, &[1, 2, 3], 1);
    let visit = active_visit(&conn).unwrap().0;
    assert_eq!(visit_page_ids(&visit, 1), vec![1, 2, 3]);
    // Pages slice the frozen visit order; a beyond-end page is empty.
    assert_eq!(visit_page_ids(&visit, 2), Vec::<i64>::new());
    let many: Vec<i64> = (1..=21).collect();
    assert_eq!(visit_page_ids(&many, 2), vec![21]);
}

#[test]
fn i06_exhaustion_states_and_anchor_and_non_news_projection() {
    assert_eq!(exhaustion_state(0, 0), "empty");
    assert_eq!(exhaustion_state(5, 0), "past-end");
    assert_eq!(exhaustion_state(5, 3), "none");
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute("INSERT INTO stories(url,title,summary,body,source,topic,significance,published) VALUES('https://example.com/music','Album','m','music body','Ex','music',0,100)", []).unwrap();
    conn.execute("INSERT INTO stories(url,title,summary,body,source,topic,significance,published) VALUES('https://example.com/news','News','n','news body','Ex','world',50,90)", []).unwrap();
    start_visit(&conn, &[1, 2], 1);
    let visit = active_visit(&conn).unwrap().0;
    assert_eq!(anchor_page(&visit, 2), Some(1));
    assert_eq!(anchor_page(&visit, 99), None);
    // Non-news subject traverses the shared feed projection and sealed page.
    let sealed = visit_page_ids(&visit, 1);
    let by_ids = load_stories_by_ids(&conn, &sealed);
    assert_eq!(by_ids.iter().map(|s| s.id).collect::<Vec<_>>(), sealed);
    let stories = load_stories(&conn);
    assert!(stories.iter().any(|s| s.topic == "music"));
}

#[test]
fn u02_search_maps_ranked_ids_through_the_full_pool() {
    // docs/eval-search-2026-12-30.md addendum: the handler's
    // id-to-story map used the feed-display pool, which drops
    // significance-0 stories once >= 5 substantive ones exist, so
    // the truth the ranking found was deleted before rendering.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..6 {
        insert_story(
            &conn,
            &Story {
                id: 0,
                url: format!("https://ex.com/f{i}"),
                title: format!("Substantive story {i}"),
                summary: String::new(),
                body: "A substantive story with real importance attached.".into(),
                source: "T".into(),
                topic: "world".into(),
                lang: "en".into(),
                published: 1,
                significance: 40,
                independent: 1,
                revision: 1,
                corrected: false,
            },
        )
        .unwrap();
    }
    insert_story(
        &conn,
        &Story {
            id: 0,
            url: "https://ex.com/true".into(),
            title: "Quiet breach disclosure".into(),
            summary: String::new(),
            body: "The company filed its data breach disclosure.".into(),
            source: "T".into(),
            topic: "tech".into(),
            lang: "en".into(),
            published: 1,
            significance: 0,
            independent: 1,
            revision: 1,
            corrected: false,
        },
    )
    .unwrap();
    let true_id: i64 = conn
        .query_row("SELECT id FROM stories WHERE significance = 0", [], |r| {
            r.get(0)
        })
        .unwrap();
    // 6 substantive stories exist, so the feed-display pool would
    // drop the significance-0 true answer; the mapping must keep it.
    let mapped = stories_for_ranked_ids(&conn, &[true_id, 1]);
    let mapped_ids: Vec<i64> = mapped.iter().map(|s| s.id).collect();
    assert_eq!(
        mapped_ids.len(),
        2,
        "both ranked ids survive: {mapped_ids:?}"
    );
    assert_eq!(mapped[0].id, true_id, "ranking order is preserved");
    assert!(mapped[0].url.ends_with("/true"));
}

#[test]
fn e01_correction_notice_warns_and_lists_prior_revisions() {
    let dir = std::env::temp_dir().join(format!("rb-corr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mut s = Story {
        id: 0,
        url: "https://ex.com/a".into(),
        title: "Old title".into(),
        summary: "S".into(),
        body: "B".into(),
        source: "Src".into(),
        topic: "t".into(),
        lang: "en".into(),
        published: 0,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &s).unwrap();
    s.title = "Corrected title".into();
    s.body = "Corrected body.".into();
    s.corrected = true;
    insert_story(&conn, &s).unwrap();
    let cur = get_story(&conn, 1).unwrap();
    assert_eq!(cur.revision, 2);
    let html = correction_notice(&conn, &cur);
    assert!(!html.contains("Correction:"));
    assert!(!html.contains("this story has been updated"));
    assert!(html.contains("Previous version(s) preserved"));
    assert!(html.contains("Old title"));
    assert!(!html.contains("<script>"));
    let _ = std::fs::remove_dir_all(&dir);
}

// The old e02_ask_and_research_cancel_in_flight_requests was vacuous: it
// source-scanned main.rs for "AbortController" strings that only existed in
// its own assertions, and no abort mechanism exists in the client or the
// server. Removed in G19; real client-side cancellation is a follow-up task
// in docs/build/improvements.md.

#[test]
fn g39_byte_range_parsing_is_honest() {
    // G39: the media route honours one byte range and nothing exotic. The
    // parser is pure, so every shape is pinned here; the e2e (x02) pins the
    // bytes that come back.
    let rng = |spec: &str, len: u64| -> ByteRange {
        let owned = spec.to_string();
        parse_byte_range(Some(&owned), len)
    };
    let len = 150;
    // No header or unknown unit: whole resource.
    assert_eq!(parse_byte_range(None, len), ByteRange::Whole);
    assert_eq!(rng("items=0-1", len), ByteRange::Whole);
    // Malformed specs are ignored per the RFC, not refused.
    assert_eq!(rng("bytes=abc", len), ByteRange::Whole);
    assert_eq!(rng("bytes=5", len), ByteRange::Whole);
    assert_eq!(rng("bytes=-", len), ByteRange::Whole);
    // Multipart: not supported, serve everything.
    assert_eq!(rng("bytes=0-1,5-6", len), ByteRange::Whole);
    // Plain and open-ended ranges.
    assert_eq!(rng("bytes=0-99", len), ByteRange::Span(0, 99));
    assert_eq!(rng("bytes=100-", len), ByteRange::Span(100, len - 1));
    // An end past the resource is clamped, not refused.
    assert_eq!(rng("bytes=100-999", len), ByteRange::Span(100, len - 1));
    // Suffix ranges.
    assert_eq!(rng("bytes=-50", len), ByteRange::Span(100, 149));
    assert_eq!(rng("bytes=-999", len), ByteRange::Span(0, len - 1));
    // Unsatisfiable: start at or past the end, reversed, zero suffix, empty
    // resource.
    assert_eq!(rng("bytes=150-", len), ByteRange::Unsatisfiable);
    assert_eq!(rng("bytes=200-300", len), ByteRange::Unsatisfiable);
    assert_eq!(rng("bytes=50-10", len), ByteRange::Unsatisfiable);
    assert_eq!(rng("bytes=-0", len), ByteRange::Unsatisfiable);
    assert_eq!(rng("bytes=0-", 0), ByteRange::Unsatisfiable);
}
