//! jobs area tests, moved verbatim from the inline module in
//! main.rs (G19 step 1).
use super::tests_common::TempDb;
use super::*;
use crate::health::health_budget_line;
use crate::ingest::source_identity;
use crate::jobs::{
    JOB_RETRY_BACKOFF_SECS, MAX_JOB_ATTEMPTS, claim_job, enqueue_cluster_judgments_with, fail_job,
    job_active_or_failed_today, lease_secs_for,
};
use rainbow_core::strip_tags;
use rainbow_store::{
    SCHEMA, add_story_figures_spec_column, backfill_story_tokens, cleanup_stored_text,
};

#[test]
fn prune_finished_jobs_bounds_the_table_and_keeps_recent_and_open() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    let old = now - 10 * 86_400;
    let recent = now - 86_400;
    // An old done job, an old failed job, a recent done job, and open
    // (queued/leased) jobs at any age: only the old finished ones go.
    let add = |status: &str, created: i64, done_at: Option<i64>| {
        conn.execute(
            "INSERT INTO jobs(kind,payload,status,created,done_at) VALUES('summary','p',?1,?2,?3)",
            params![status, created, done_at],
        )
        .unwrap();
    };
    add("done", old, Some(old));
    add("failed", old, None);
    add("done", recent, Some(recent));
    add("queued", old, None);
    add("leased", old, None);
    assert_eq!(prune_finished_jobs(&conn, now), 2, "old done+failed go");
    let left: Vec<String> = conn
        .prepare("SELECT status FROM jobs ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(
        left,
        vec![
            "done".to_string(),
            "queued".to_string(),
            "leased".to_string()
        ],
        "recent finished and all open jobs survive"
    );
}

#[test]
fn health_checks_flags_failing_stale_and_stuck_sources_and_jobs() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    // A healthy source, one with a high fail count, one never fetched,
    // and one checked long ago (stale).
    conn.execute(
            "INSERT INTO sources(name,url,enabled,last_checked,last_status,fail_count) VALUES('good','https://a',1,?1,'ok',0)",
            params![now],
        ).unwrap();
    conn.execute(
            "INSERT INTO sources(name,url,enabled,last_checked,last_status,fail_count) VALUES('bad','https://b',1,?1,'error',5)",
            params![now],
        ).unwrap();
    conn.execute(
            "INSERT INTO sources(name,url,enabled,last_checked,last_status,fail_count) VALUES('never','https://c',1,0,'',0)",
            [],
        ).unwrap();
    conn.execute(
            "INSERT INTO sources(name,url,enabled,last_checked,last_status,fail_count) VALUES('stale','https://d',1,?1,'ok',0)",
            params![now - 100 * 3600],
        ).unwrap();
    // A job stuck past its lease, plus recent feed activity.
    conn.execute(
            "INSERT INTO jobs(kind,payload,status,lease_until,created) VALUES('summary','p','leased',?1,?2)",
            params![now - 600, now - 60],
        ).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://e','t','world',1,?1)",
            params![now - 3600],
        ).unwrap();

    let issues = health_checks(&conn, now);
    let areas: Vec<&str> = issues.iter().map(|i| i.area).collect();
    assert!(areas.contains(&"sources"), "source issues reported");
    assert!(areas.contains(&"jobs"), "stuck lease reported");
    let msgs: Vec<String> = issues.iter().map(|i| i.message.clone()).collect();
    assert!(
        msgs.iter().any(|m| m.contains("bad")),
        "failing source named: {msgs:?}"
    );
    assert!(
        msgs.iter().any(|m| m.contains("never")),
        "never-fetched source named: {msgs:?}"
    );
    assert!(
        msgs.iter().any(|m| m.contains("stale")),
        "stale source named: {msgs:?}"
    );
    assert!(
        issues.iter().any(|i| i.severity == "error"),
        "failing source is an error"
    );
    // The healthy source must not be named.
    assert!(
        !msgs.iter().any(|m| m.contains("good")),
        "healthy source not flagged: {msgs:?}"
    );
}

#[test]
fn health_checks_flags_dormant_sources_but_not_low_frequency_ones() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    // A source fetched fine whose newest story is 90 days old (a publisher
    // that stopped writing), a low-frequency source whose newest story is 15
    // days old (legitimately sparse), and a healthy source with fresh stories.
    let src = |name: &str, latest: i64| {
        conn.execute(
            "INSERT INTO sources(name,url,enabled,last_checked,last_status,fail_count) VALUES(?1,?2,1,?3,'ok',0)",
            params![name, format!("https://{name}"), now - 60],
        ).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,source,topic,published) VALUES(?1,'t',?2,'world',?3)",
            params![format!("https://{name}/1"), name, latest],
        )
        .unwrap();
    };
    src("zombie", now - 90 * 86_400);
    src("sparse", now - 15 * 86_400);
    src("fresh", now - 3600);

    let issues = health_checks(&conn, now);
    let msgs: Vec<String> = issues.iter().map(|i| i.message.clone()).collect();
    assert!(
        msgs.iter()
            .any(|m| m.contains("dormant") && m.contains("zombie")),
        "dormant source named: {msgs:?}"
    );
    assert!(
        !msgs
            .iter()
            .any(|m| m.contains("sparse") && m.contains("dormant")),
        "low-frequency source not flagged dormant: {msgs:?}"
    );
    assert!(
        !msgs
            .iter()
            .any(|m| m.contains("fresh") && m.contains("dormant")),
        "healthy source not flagged dormant: {msgs:?}"
    );
    // The dormant warning is a warn, not an error.
    let dormant_issue = issues
        .iter()
        .find(|i| i.message.contains("dormant"))
        .expect("dormant issue present");
    assert_eq!(dormant_issue.severity, "warn");
}

#[test]
fn h8_failed_job_warning_breaks_down_by_kind_and_names_newest() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    // Stories 1 and 2 exist; payloads above that reference removed
    // stories and are counted as noise, not as live failures.
    for u in ["https://ok-1", "https://ok-2"] {
        conn.execute(
                "INSERT INTO stories(url,title,topic,significance,published) VALUES(?1,'t','world',1,?2)",
                params![u, now],
            )
            .unwrap();
    }
    // 20 summary failures: 2 valid, 18 orphaned.
    for p in ["1", "2"] {
        conn.execute(
                "INSERT INTO jobs(kind,payload,status,attempts,done_at,created) VALUES('summary',?1,'failed',3,?2,?2)",
                params![p, now - 3600],
            )
            .unwrap();
    }
    for id in 101..119 {
        conn.execute(
                "INSERT INTO jobs(kind,payload,status,attempts,done_at,created) VALUES('summary',?1,'failed',3,?2,?2)",
                params![id.to_string(), now - 3600],
            )
            .unwrap();
    }
    // 3 comparison failures, the newest of a cluster pair payload. Each
    // carries a recorded reason; the third is over 80 chars to prove the
    // truncation in the newest-failure lines (T61/F30).
    for (p, when, err) in [
        ("1", now - 60, "model returned 429".to_string()),
        ("2", now - 61, "endpoint unreachable".to_string()),
        (
            "https://x.example/a|https://y.example/b",
            now - 62,
            "x".repeat(120),
        ),
    ] {
        conn.execute(
                "INSERT INTO jobs(kind,payload,status,attempts,done_at,created,last_error) VALUES('comparison',?1,'failed',3,?2,?2,?3)",
                params![p, when, err],
            )
            .unwrap();
    }
    let issues = health_checks(&conn, now);
    let msg = issues
        .iter()
        .find(|i| i.area == "jobs" && i.message.contains("failed in the last 24h"))
        .expect("the warning is present")
        .message
        .clone();
    assert!(
        msg.contains("summary=20") && msg.contains("comparison=3"),
        "kind breakdown: {msg}"
    );
    assert!(
        msg.contains("18 reference removed stories"),
        "orphaned payloads counted as noise: {msg}"
    );
    assert!(
        msg.contains("newest:") && msg.contains("comparison") && msg.contains("x3"),
        "newest failures named with attempts: {msg}"
    );
    assert!(
        msg.contains("last_error=model returned 429")
            && msg.contains("last_error=endpoint unreachable"),
        "newest failure lines carry the recorded reason: {msg}"
    );
    assert!(
        msg.contains(&"x".repeat(80)) && !msg.contains(&"x".repeat(81)),
        "a long reason is truncated to 80 chars: {msg}"
    );
    // Below the threshold, nothing is reported.
    let conn2 = Connection::open_in_memory().unwrap();
    conn2.execute_batch(SCHEMA).unwrap();
    for _ in 0..20 {
        conn2.execute(
                "INSERT INTO jobs(kind,payload,status,attempts,done_at,created) VALUES('summary','1','failed',3,?1,?1)",
                params![now - 60],
            )
            .unwrap();
    }
    assert!(
        !health_checks(&conn2, now)
            .iter()
            .any(|i| i.message.contains("failed in the last 24h")),
        "the threshold is unchanged"
    );
}

#[test]
fn s02_extractive_gist_validates_at_offsets_or_returns_none() {
    let body = "A ceasefire was agreed in the border town after long talks. The agreement holds so far. Nothing else relevant here.";
    let terms = vec!["ceasefire".to_string(), "border".to_string()];
    let (gist, cites) = extractive_gist(body, &terms).unwrap();
    assert!(
        gist.contains("ceasefire"),
        "gist uses a matching passage: {gist}"
    );
    assert_ne!(cites, Vec::<EvidencePassage>::new());
    for c in &cites {
        assert!(
            validate_evidence(body, c),
            "every citation validates at its offsets"
        );
    }
    // No matching terms means no gist rather than an invention.
    let none_terms = vec!["zzqq".to_string()];
    assert!(extractive_gist(body, &none_terms).is_none());
}

#[test]
fn s02_extractive_gist_demotes_furniture_piles() {
    // Regression (live story 1578, 2026-12-30): a period inside
    // "Daniel J. Willis" split the sentence and the next segment
    // opened with the surname plus a section heading ("Willis Student
    // performance No year in education ..."), so the extractive gist
    // started with glued furniture. The pile guard demotes such
    // segments in favour of clean sentences.
    let body = "Daniel J. Willis Student performance education scores fell last year. The newsroom took a closer look at one issue in education each week. Our topics ranged from demographics to college transfer rates.";
    let terms = vec!["education".to_string()];
    let (gist, cites) = extractive_gist(body, &terms).unwrap();
    assert!(
        !gist.contains("Willis") && !gist.contains("Student performance"),
        "furniture pile demoted: {gist}"
    );
    assert!(
        gist.contains("The newsroom"),
        "a clean sentence leads: {gist}"
    );
    // Soft-misfire is documented: a genuine opener that starts with
    // two capitalised words ("Every Monday ...") is demoted too, and
    // a runner-up sentence takes its place. No invented text either
    // way; the guard only reorders validated candidates.
    for c in &cites {
        assert!(validate_evidence(body, c), "citations still validate");
    }
    // All-flagged bodies keep the scored order: the guard alone never
    // empties a gist.
    let piled =
        "Maria Lopez Survey results show a shift. Anna Bell Funding follows the same pattern.";
    let (gist2, _) = extractive_gist(piled, &["shift".to_string(), "funding".to_string()]).unwrap();
    assert!(
        gist2.contains("Maria Lopez") || gist2.contains("Anna Bell"),
        "all-flagged body still gists: {gist2}"
    );
    // Genuine openers are untouched: one capital before the run
    // breaks, and acronym openers.
    assert!(!opens_with_name_pile(
        "No year in education news is complete"
    ));
    assert!(!opens_with_name_pile(
        "There, that\u{2019}s better than a triple espresso"
    ));
    assert!(!opens_with_name_pile("NASA announces a new mission"));
    assert!(opens_with_name_pile(
        "Willis Student performance No year in education"
    ));
}

#[test]
fn sentence_citations_extractive_gist_binds_each_sentence_to_its_passage() {
    // The extractive gist is exact by construction: every displayed
    // sentence is one validated passage, so each binding points at its
    // own citation index and the sentence text is the excerpt.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let body = "The council approved the transit measure 7-2 on Tuesday. The measure funds new bus service through 2028. Council members debated the proposal for three hours before the final vote. Riders said the wait had been long.";
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected)
             VALUES('https://ex.com/sc1','Council votes on the transit measure','s',?1,'Src','world','en',1,40,1,1,0)",
            [body],
        )
        .unwrap();
    let s = get_story(&conn, conn.last_insert_rowid()).unwrap();
    let (gist, model, cites, timeline, sent_json) = generate_summary(&conn, &s).unwrap();
    assert_eq!(model, "extractive", "no provider in tests: extractive");
    assert!(timeline.is_empty(), "extractive path carries no timeline");
    write_summary(&conn, s.id, 1, &gist, &model, &cites, &timeline, &sent_json).unwrap();
    let stored: String = conn
        .query_row(
            "SELECT sentence_citations FROM story_summaries WHERE story_id=?1",
            [s.id],
            |r| r.get(0),
        )
        .unwrap();
    let sent: Value = serde_json::from_str(&stored).unwrap();
    let cite_arr: Value = serde_json::from_str(&cites).unwrap();
    let sent_arr = sent.as_array().unwrap();
    let cites_len = cite_arr.as_array().unwrap().len();
    assert!(!sent_arr.is_empty(), "gist has sentences: {gist}");
    assert_eq!(sent_arr.len(), cites_len, "one binding per sentence");
    for (i, entry) in sent_arr.iter().enumerate() {
        let ids = entry["citation_ids"].as_array().unwrap();
        assert_eq!(ids.len(), 1, "sentence {i} binds exactly one passage");
        assert_eq!(
            ids[0].as_u64(),
            Some(i as u64),
            "sentence {i} binds its own index"
        );
        let excerpt = cite_arr[i]["excerpt"].as_str().unwrap();
        assert_eq!(entry["sentence"].as_str().unwrap(), excerpt);
        assert!(gist.contains(excerpt), "sentence is displayed in the gist");
    }
}

#[test]
fn sentence_citation_binding_is_conservative_and_unambiguous() {
    // Model-written sentences bind only on unambiguous support: a
    // verbatim quoted span, a shared number run, or >=2 shared content
    // terms. Weaker overlap is honest absence, never a guess.
    let cite = |excerpt: &str| EvidencePassage {
        story_id: 1,
        revision: 1,
        start: 0,
        end: excerpt.len(),
        excerpt: excerpt.to_string(),
    };
    let cites = vec![
        cite("The council approved the measure 7-2 on Tuesday."),
        cite("Riders said the vote was long overdue."),
        cite("The tally reached 45 in favor."),
    ];
    // Unrelated sentence: nothing binds.
    assert!(
        bind_sentence_citations("The weather turned cold and rainy.", &cites).is_empty(),
        "unrelated sentence binds nothing"
    );
    // One shared content term is below the minimum.
    assert!(
        bind_sentence_citations("The council meeting ran late.", &cites).is_empty(),
        "single shared term does not bind"
    );
    // Two or more shared content terms bind.
    assert_eq!(
        bind_sentence_citations("The council approved a similar measure.", &cites),
        vec![0]
    );
    // A verbatim quoted span binds (typographic quotes fold first).
    assert_eq!(
        bind_sentence_citations("One rider called the result \"long overdue\".", &cites),
        vec![1],
        "quote span binds its passage"
    );
    assert_eq!(
        bind_sentence_citations(
            "One rider called the result \u{201c}long overdue\u{201d}.",
            &cites
        ),
        vec![1],
        "folded quote still binds"
    );
    // A shared number run binds.
    assert!(
        bind_sentence_citations("The final tally was 45 in favor.", &cites).contains(&2),
        "number run binds"
    );
    // Single digits carry no signal.
    assert!(
        bind_sentence_citations("Three members voted 2 to 1.", &cites).is_empty(),
        "single digits do not bind"
    );
}

#[test]
fn s06_article_backlog_drain_selects_visible_thin_untried() {
    // Backlog drain (2026-12-30): the ingest budget only fetches the
    // first stories inserted per run, leaving visible thin stories
    // unfetched forever. The drain selects stories with a < 160-char
    // body, significance > 0 (visible), and no article_texts row yet
    // (success or failure: one attempt per story).
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let long = "x".repeat(160);
    conn.execute(
            "INSERT INTO stories(url,title,topic,source,significance,published,body) VALUES
             ('https://ex.com/a','A','world','TestWire',30,100,'short body here'),
             ('https://ex.com/b','B','world','TestWire',0,100,'thin but filler'),
             ('https://ex.com/c','C','world','TestWire',30,101,?1),
             ('https://ex.com/d','D','world','TestWire',30,99,'short body again'),
             ('https://fixture.rainbow.local/e','E','world','Fixture Wire (synthetic)',30,102,'fixture thin body')",
            params![long],
        )
        .unwrap();
    // story 4 already tried (a failure row counts as tried).
    conn.execute(
            "INSERT INTO article_texts(story_id,body,url,fetched,error) VALUES (4,'','https://ex.com/d',1,'boom')",
            [],
        )
        .unwrap();
    // The fixture story (id 5) outranks story 1 on published, but the
    // synthetic source is excluded, so only story 1 is selected.
    assert_eq!(enqueue_thin_article_fetches(&conn, 5), 1);
    let payload: String = conn
        .query_row("SELECT payload FROM jobs WHERE kind='article'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(payload, "1", "only the visible thin untried story");
    // The budget caps the batch.
    conn.execute(
        "INSERT INTO stories(url,title,topic,significance,published,body) VALUES
             ('https://ex.com/e','E','world',20,98,'thin e'),
             ('https://ex.com/f','F','world',10,97,'thin f')",
        [],
    )
    .unwrap();
    assert_eq!(enqueue_thin_article_fetches(&conn, 1), 1);
    // Zero disables the drain entirely.
    conn.execute("DELETE FROM jobs", []).unwrap();
    assert_eq!(enqueue_thin_article_fetches(&conn, 0), 0);
    let jobs: i64 = conn
        .query_row("SELECT COUNT(*) FROM jobs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(jobs, 0);
}

#[test]
fn s06_article_backlog_config_defaults_and_clamps() {
    let (entries, unknown) = parse_config("[fetch.articles]\nbacklog_per_tick = \"5\"\n");
    assert!(unknown.is_empty(), "key must be known: {unknown:?}");
    assert_eq!(article_backlog_config(&entries), 5);
    assert_eq!(article_backlog_config(&[]), 5, "default when absent");
    let (over, _) = parse_config("[fetch.articles]\nbacklog_per_tick = \"99\"\n");
    assert_eq!(article_backlog_config(&over), 20, "clamped to 20");
    let (off, _) = parse_config("[fetch.articles]\nbacklog_per_tick = \"0\"\n");
    assert_eq!(article_backlog_config(&off), 0, "0 disables");
}

#[test]
fn s06_article_job_records_guarded_failure_and_commits() {
    // A loopback URL is refused by the SSRF guard, so the attempt runs
    // without network: a failure row is recorded and the job commits
    // (the attempt happened). The story then has an article_texts row,
    // so future drains skip it.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published,body) VALUES('http://127.0.0.1/x','T','world',30,1,'short body')",
            [],
        )
        .unwrap();
    let id = conn.last_insert_rowid();
    enqueue_job(&conn, "article", &id.to_string());
    assert_eq!(run_one_job(&conn, "w1", 100), Some(1));
    let (body, err_len): (String, i64) = conn
        .query_row(
            "SELECT body, LENGTH(error) FROM article_texts WHERE story_id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(body, "", "failure row keeps body empty");
    assert!(err_len > 0, "failure reason recorded");
    let status: String = conn
        .query_row("SELECT status FROM jobs WHERE id=1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "done");
    assert_eq!(
        enqueue_thin_article_fetches(&conn, 5),
        0,
        "tried story is excluded from future drains"
    );
}

#[test]
fn s02_generate_summary_is_none_for_thin_sources() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute("INSERT INTO stories(url,title,topic,significance,published,body) VALUES('https://ex.com/t','Title','world',1,1,'tiny')", []).unwrap();
    let id = conn.last_insert_rowid();
    let story = get_story(&conn, id).unwrap();
    assert!(
        generate_summary(&conn, &story).is_none(),
        "thin sources are not summarized"
    );
}

#[test]
fn s02_summary_job_runs_extractive_and_pins_revision() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let body = "A ceasefire was agreed in the border town after long talks. The agreement holds so far, and both sides report quiet streets. Observers note the calm has lasted through the night.";
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published,body,revision) VALUES('https://ex.com/c','Ceasefire agreed in the border town','world',10,1,?1,1)",
            [body],
        )
        .unwrap();
    let id = conn.last_insert_rowid();
    enqueue_job(&conn, "summary", &id.to_string());
    let job = conn
        .query_row("SELECT id FROM jobs WHERE kind='summary'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap();
    // No provider configured in the test environment: extractive path.
    assert!(run_one_job(&conn, "test-worker", 100).is_some());
    let sum = summary_for(&conn, id, 1);
    assert!(sum.is_some(), "summary stored by the worker");
    let sum = sum.unwrap();
    assert_eq!(sum["model"], "extractive");
    assert!(sum["body"].as_str().unwrap().contains("ceasefire"));
    assert_ne!(
        sum["citations"].as_array().unwrap().as_slice(),
        &[] as &[Value]
    );
    let done: i64 = conn
        .query_row("SELECT status='done' FROM jobs WHERE id=?1", [job], |r| {
            r.get(0)
        })
        .unwrap();
    assert_ne!(done, 0, "job committed");
    // A correction bumps the revision: the story's current revision has
    // no gist, so the read page shows none; the old gist stays pinned to
    // revision 1 as history and is never served for the new revision.
    conn.execute("UPDATE stories SET revision=2 WHERE id=?1", [id])
        .unwrap();
    assert!(
        summary_for(&conn, id, 2).is_none(),
        "the corrected revision awaits a new gist"
    );
    assert!(
        summary_for(&conn, id, 1).is_some(),
        "the old gist stays pinned to its revision"
    );
}

#[test]
fn s02_enqueue_head_summaries_skips_summarized_and_pending() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 1..=3 {
        conn.execute(
                "INSERT INTO stories(url,title,body,topic,significance,published) VALUES(?1,'T',?2,'world',1,1)",
                params![
                    format!("https://ex.com/{i}"),
                    "A body long enough to clear the thin floor for summaries. The story carries real text so the summary path has something grounded to work with, and it runs well past the floor so the enqueue tests focus on state logic rather than the floor itself."
                ],
            )
            .unwrap();
    }
    let ids: Vec<i64> = (1..=3).collect();
    start_visit(&conn, &ids, 1);
    // Story 1 already has a current-revision summary; story 2 has a
    // pending job; story 3 is fresh.
    store_summary(&conn, 1, 1, "gist", "extractive", "[]");
    enqueue_job(&conn, "summary", &2.to_string());
    let n = enqueue_head_summaries(&conn, 10);
    assert_eq!(n, 1, "only the fresh story is enqueued");
    let pending: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE kind='summary' AND status IN ('queued','leased')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(pending, 2, "story 2 not double-enqueued");
    // The cap bounds a single run.
    let n = enqueue_head_summaries(&conn, 0);
    assert_eq!(n, 0, "cap 0 enqueues nothing");
}

#[test]
fn enqueue_visible_summaries_uses_article_only_when_feed_body_thin() {
    // T69: the thin-floor check inspects the stored feed body first and
    // only reads the fetched article (display_body) when that body is
    // thin, so a thick-feed story is gisted without an article_texts
    // read. Enqueue decisions are unchanged: a thin feed body backed by
    // a rich article still gists, a thin feed body with no article does
    // not, and a thick feed body gists on its own.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let thin = "too short to gist on its own";
    let thick = "x".repeat(200);
    let rich_article = "y".repeat(400);
    // Story 1: thin feed body, rich fetched article -> enqueued via article.
    conn.execute(
            "INSERT INTO stories(url,title,topic,source,significance,published,body) VALUES('https://ex.com/a','A','world','TestWire',30,100,?1)",
            params![thin],
        )
        .unwrap();
    let a = conn.last_insert_rowid();
    conn.execute(
            "INSERT INTO article_texts(story_id,body,url,fetched,error) VALUES(?1,?2,'https://ex.com/a',1,'')",
            params![a, rich_article],
        )
        .unwrap();
    // Story 2: thin feed body, no article -> not enqueued.
    conn.execute(
            "INSERT INTO stories(url,title,topic,source,significance,published,body) VALUES('https://ex.com/b','B','world','TestWire',30,100,?1)",
            params![thin],
        )
        .unwrap();
    // Story 3: thick feed body, no article -> enqueued on the feed body alone.
    conn.execute(
            "INSERT INTO stories(url,title,topic,source,significance,published,body) VALUES('https://ex.com/c','C','world','TestWire',30,100,?1)",
            params![thick],
        )
        .unwrap();

    let n = enqueue_visible_summaries(&conn, 10);
    assert_eq!(
        n, 2,
        "story 1 (article-backed) and story 3 (thick feed) enqueue; story 2 does not"
    );
    let mut queued: Vec<i64> = {
        let mut st = conn
            .prepare("SELECT CAST(payload AS INTEGER) FROM jobs WHERE kind='summary' AND status='queued'")
            .unwrap();
        st.query_map([], |r| r.get(0))
            .unwrap()
            .filter_map(Result::ok)
            .collect()
    };
    queued.sort_unstable();
    assert_eq!(
        queued,
        vec![a, 3],
        "only the article-backed and thick-feed stories are queued"
    );
}

#[test]
fn g3_revised_story_requeues_summary_and_never_shows_a_stale_gist() {
    // G3: a corrected revision invalidates the pinned summary. The
    // enqueue path must see no current-revision summary and requeue,
    // and the render path must show nothing rather than the old gist.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let long = |tag: &str| {
        format!(
            "The {tag} body runs well past the thin floor so the summary path has real grounded text to work with, and it keeps going with plain sentences about the budget figure so the extractive fallback has something verifiable to select."
        )
    };
    conn.execute(
            "INSERT INTO stories(url,title,body,topic,significance,published) VALUES('https://ex.com/g3','T',?1,'world',1,1)",
            params![long("original")],
        )
        .unwrap();
    let id = conn.last_insert_rowid();
    start_visit(&conn, &[id], 1);
    store_summary(&conn, id, 1, "old gist", "extractive", "[]");
    // Current revision has a summary: nothing to enqueue.
    assert_eq!(enqueue_head_summaries(&conn, 10), 0);
    // The publisher revises: revision bumps, the old gist is stale.
    conn.execute(
        "UPDATE stories SET body=?1, revision=2, corrected=1 WHERE id=?2",
        params![long("corrected"), id],
    )
    .unwrap();
    conn.execute(
            "INSERT INTO story_revisions(story_id,revision,url,title,summary,body,source,saved_at) VALUES(?1,1,'https://ex.com/g3','T','s',?2,'',1)",
            params![id, long("original")],
        )
        .unwrap();
    let s = get_story(&conn, id).unwrap();
    assert_eq!(s.revision, 2);
    assert_eq!(
        gist_html(&conn, &s, false),
        "",
        "the stale gist is not shown"
    );
    // The enqueue path requeues the story for its new revision.
    assert_eq!(
        enqueue_head_summaries(&conn, 10),
        1,
        "the revised story is enqueued again"
    );
    let queued: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE kind='summary' AND status='queued' AND payload=?1",
            params![id.to_string()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(queued, 1);
}

#[test]
fn job_active_or_failed_today_cooldown() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now = now();
    let day_start = now.div_euclid(86_400) * 86_400;
    // No jobs at all.
    assert!(!job_active_or_failed_today(&conn, "summary", "p", now));
    // An active job blocks re-enqueue.
    conn.execute(
        "INSERT INTO jobs(kind,payload,status,created) VALUES('summary','p','queued',?1)",
        [now],
    )
    .unwrap();
    assert!(
        job_active_or_failed_today(&conn, "summary", "p", now),
        "queued blocks"
    );
    conn.execute("UPDATE jobs SET status='leased' WHERE payload='p'", [])
        .unwrap();
    assert!(
        job_active_or_failed_today(&conn, "summary", "p", now),
        "leased blocks"
    );
    // A done job does not block.
    conn.execute("UPDATE jobs SET status='done' WHERE payload='p'", [])
        .unwrap();
    assert!(
        !job_active_or_failed_today(&conn, "summary", "p", now),
        "done does not block"
    );
    // A job that failed today blocks: the budget is spent, so a retry
    // would only fail again until the day rolls over.
    conn.execute(
        "INSERT INTO jobs(kind,payload,status,created) VALUES('summary','f','failed',?1)",
        [day_start + 60],
    )
    .unwrap();
    assert!(
        job_active_or_failed_today(&conn, "summary", "f", now),
        "failed today blocks"
    );
    // A job that failed before today does not block: the budget refreshed.
    conn.execute(
        "INSERT INTO jobs(kind,payload,status,created) VALUES('summary','old','failed',?1)",
        [day_start - 60],
    )
    .unwrap();
    assert!(
        !job_active_or_failed_today(&conn, "summary", "old", now),
        "an older failure does not block"
    );
    // The check is scoped to the kind and the payload.
    assert!(
        !job_active_or_failed_today(&conn, "cluster", "f", now),
        "a different kind does not block"
    );
    assert!(
        !job_active_or_failed_today(&conn, "summary", "other", now),
        "a different payload does not block"
    );
}

#[test]
fn enqueue_head_summaries_skips_today_failure_but_retries_older() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let body = "A body long enough to clear the thin floor for summaries. The story carries real text so the summary path has something grounded to work with, and it runs well past the floor so the enqueue tests focus on state logic rather than the floor itself.";
    for i in 1..=3 {
        conn.execute(
                "INSERT INTO stories(url,title,body,topic,significance,published) VALUES(?1,'T',?2,'world',1,1)",
                params![format!("https://ex.com/{i}"), body],
            )
            .unwrap();
    }
    let ids: Vec<i64> = (1..=3).collect();
    start_visit(&conn, &ids, 1);
    let now = now();
    let day_start = now.div_euclid(86_400) * 86_400;
    // Story 1's summary job failed today (budget spent): leave it alone.
    conn.execute(
        "INSERT INTO jobs(kind,payload,status,created) VALUES('summary','1','failed',?1)",
        [day_start + 60],
    )
    .unwrap();
    // Story 2's summary job failed before today (budget refreshed): retry.
    conn.execute(
        "INSERT INTO jobs(kind,payload,status,created) VALUES('summary','2','failed',?1)",
        [day_start - 60],
    )
    .unwrap();
    let n = enqueue_head_summaries(&conn, 10);
    assert_eq!(
        n, 2,
        "story 1 (failed today) skipped; stories 2 and 3 enqueued"
    );
    let q1: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM jobs WHERE kind='summary' AND payload='1' AND status IN ('queued','leased')",
                [],
                |r| r.get(0),
            )
            .unwrap();
    let q2: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM jobs WHERE kind='summary' AND payload='2' AND status IN ('queued','leased')",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(q1, 0, "today's failure is not re-enqueued");
    assert_eq!(q2, 1, "yesterday's failure is retried");
}

#[test]
fn saved_summaries_backfill_is_bounded_and_skips_done() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let body = "A body long enough to clear the thin floor for summaries. The story carries real text so the summary path has something grounded to work with, and it runs well past the floor so the enqueue tests focus on state logic rather than the floor itself.";
    for i in 1..=4 {
        conn.execute(
                "INSERT INTO stories(url,title,body,topic,significance,published) VALUES(?1,'T',?2,'world',1,1)",
                params![format!("https://ex.com/{i}"), body],
            )
            .unwrap();
    }
    // A thin saved story is skipped, not cycled through failed jobs.
    conn.execute(
            "INSERT INTO stories(url,title,body,topic,significance,published) VALUES('https://ex.com/thin','T','tiny','world',1,1)",
            [],
        )
        .unwrap();
    let thin_id: i64 = conn
        .query_row(
            "SELECT id FROM stories WHERE url='https://ex.com/thin'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    conn.execute(
        "INSERT INTO saved(story_id,saved_at) VALUES(?1,50)",
        params![thin_id],
    )
    .unwrap();
    for (id, at) in [(1, 10i64), (2, 20), (3, 30)] {
        conn.execute(
            "INSERT INTO saved(story_id,saved_at) VALUES(?1,?2)",
            params![id, at],
        )
        .unwrap();
    }
    // Story 1 has a current-revision summary; story 2 has a pending job.
    store_summary(&conn, 1, 1, "gist", "extractive", "[]");
    enqueue_job(&conn, "summary", &2.to_string());
    let n = enqueue_saved_summaries(&conn, 10);
    assert_eq!(n, 1, "only the fresh saved story is enqueued");
    // Newest first: the cap binds.
    conn.execute("DELETE FROM jobs", []).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,body,topic,significance,published) VALUES('https://ex.com/5','T',?1,'world',1,1)",
            params![body],
        )
        .unwrap();
    let five: i64 = conn
        .query_row(
            "SELECT id FROM stories WHERE url='https://ex.com/5'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    conn.execute(
        "INSERT INTO saved(story_id,saved_at) VALUES(?1,40)",
        params![five],
    )
    .unwrap();
    let n = enqueue_saved_summaries(&conn, 1);
    assert_eq!(n, 1, "cap 1 enqueues only the newest saved story");
    let payload: String = conn
        .query_row(
            "SELECT payload FROM jobs WHERE kind='summary' AND status IN ('queued','leased')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(payload, five.to_string(), "newest saved story first");
}

#[test]
fn s02_gist_panel_renders_grounded_summary_or_nothing() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute("INSERT INTO stories(url,title,topic,significance,published,revision) VALUES('https://ex.com/g','G','world',5,1,1)", []).unwrap();
    let id = conn.last_insert_rowid();
    let s = get_story(&conn, id).unwrap();
    // No summary yet: the panel is empty, never a promise.
    assert_eq!(gist_html(&conn, &s, false), "");
    // A summary at the current revision renders with its passages.
    store_summary(
        &conn,
        id,
        1,
        "A grounded gist sentence.",
        "strata-test",
        r#"[{"story_id":1,"revision":1,"start":0,"end":11,"excerpt":"A grounded","checked":true}]"#,
    );
    let html = gist_html(&conn, &s, false);
    assert!(html.contains("The gist"), "panel renders: {html}");
    assert!(html.contains("A grounded gist sentence."), "body renders");
    assert!(html.contains("strata-test"), "the model is named");
    // Owner feedback 2026-12-30: attribution is a small badge beside
    // the heading, not a full note line eating panel space.
    assert!(
        html.contains("<h2>The gist <span class=\"badge\""),
        "badge sits in the heading: {html}"
    );
    assert!(
        !html.contains("<p class=\"note\">Generated"),
        "no full attribution note line: {html}"
    );
    assert!(
        html.contains("<blockquote><a href=\"https://ex.com/g\""),
        "the passage is cited and links to the publisher: {html}"
    );
    // A corrected story's stale gist is not shown.
    conn.execute("UPDATE stories SET revision=2 WHERE id=?1", [id])
        .unwrap();
    let s2 = get_story(&conn, id).unwrap();
    assert_eq!(gist_html(&conn, &s2, false), "", "stale gist is not shown");
}

#[test]
fn s03_cluster_needs_independent_related_version_and_single_source_says_so() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let title = "Bridge opens after long crossing debate";
    let body_a = "The bridge opened after a long debate over the crossing. Engineers say the new span will cut travel times in half for the whole region. The debate covered cost and safety for many months.";
    let body_b = "The bridge finally opened, ending a debate that lasted many months. Local officials framed the crossing as a fresh start for the region. Critics noted that the cost grew during the debate.";
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/a',?1,'Alpha',?2,'world',1,10,1)",
            params![title, body_a],
        )
        .unwrap();
    let a = conn.last_insert_rowid();
    // Wire copy: same event, independence not recorded.
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://other.com/b',?1,'Beta',?2,'world',1,9,0)",
            params![title, body_b],
        )
        .unwrap();
    let b = conn.last_insert_rowid();
    // Raw-SQL seeds bypass insert_story's token maintenance; backfill
    // the index the way migrate() does for pre-index stories.
    backfill_story_tokens(&conn).unwrap();
    let sa = get_story(&conn, a).unwrap();
    let sb = get_story(&conn, b).unwrap();
    // Viewing the independent story: only a wire copy relates, so no
    // cluster — one source means one source.
    assert!(comparison_cluster(&conn, &sa).is_none());
    // The panel says so and stops; no manufactured balance.
    let html = comparison_html(
        &conn,
        &sa,
        &related_versions_same(&conn, &sa, &model_same_set(&conn)),
    );
    assert!(
        html.contains("How coverage differs"),
        "panel present: {html}"
    );
    assert!(html.contains("one origin"), "says so: {html}");
    // Viewing the wire copy: the independent story relates, so it has
    // a cluster (its coverage is compared, not counted as the same).
    let cluster = comparison_cluster(&conn, &sb).unwrap();
    assert_eq!(cluster.len(), 2);
    // A story with no related versions gets no comparison panel at all.
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/c','Unrelated cooking story','Gamma','A cooking story with no relation to the bridge event at all and nothing in common with it.','world',1,5,1)",
            [],
        )
        .unwrap();
    let c = get_story(&conn, conn.last_insert_rowid()).unwrap();
    assert_eq!(
        comparison_html(
            &conn,
            &c,
            &related_versions_same(&conn, &c, &model_same_set(&conn))
        ),
        ""
    );
}

#[test]
fn s03_generate_comparison_is_extractive_and_cites_each_source() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let title = "Bridge opens after long crossing debate";
    let body_a = "The bridge opened after a long debate over the crossing. Engineers say the new span will cut travel times in half for the whole region. The debate covered cost and safety for many months.";
    let body_b = "The bridge finally opened, ending a debate that lasted many months. Local officials framed the crossing as a fresh start for the region. Critics noted that the cost grew during the debate.";
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/a',?1,'Alpha',?2,'world',1,10,1)",
            params![title, body_a],
        )
        .unwrap();
    let a = conn.last_insert_rowid();
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/b',?1,'Beta',?2,'world',1,9,1)",
            params![title, body_b],
        )
        .unwrap();
    let _b = conn.last_insert_rowid();
    // Raw-SQL seeds bypass insert_story's token maintenance; backfill
    // the index the way migrate() does for pre-index stories.
    backfill_story_tokens(&conn).unwrap();
    let sa = get_story(&conn, a).unwrap();
    let (body, model, cites_json, sent_json) = generate_comparison(&conn, &sa).unwrap();
    assert_eq!(model, "extractive", "no provider in tests: extractive");
    // Sentence-level citations: each per-source line binds to its own
    // passage index, in display order.
    let sent_cites: Value = serde_json::from_str(&sent_json).unwrap();
    let sent_arr = sent_cites.as_array().unwrap();
    let cite_arr: Value = serde_json::from_str(&cites_json).unwrap();
    let cite_len = cite_arr.as_array().unwrap().len();
    assert_eq!(
        sent_arr.len(),
        cite_len,
        "one binding per comparison line: {sent_arr:?}"
    );
    for (i, entry) in sent_arr.iter().enumerate() {
        let ids = entry["citation_ids"].as_array().unwrap();
        assert_eq!(ids.len(), 1, "line {i} binds exactly one passage");
        assert_eq!(ids[0].as_u64(), Some(i as u64), "line {i} binds its index");
        assert!(
            body.contains(entry["sentence"].as_str().unwrap()),
            "sentence is a displayed line: {entry:?}"
        );
    }
    assert!(body.contains("Alpha:"), "per-source line: {body}");
    assert!(body.contains("Beta:"), "per-source line: {body}");
    let cites: Value = serde_json::from_str(&cites_json).unwrap();
    let arr = cites.as_array().unwrap();
    assert!(arr.len() >= 2, "one passage per source: {arr:?}");
    // Every citation validates against its own story's stored text.
    for c in arr {
        let sid = c["story_id"].as_i64().unwrap();
        let story = get_story(&conn, sid).unwrap();
        let ev = EvidencePassage {
            story_id: sid,
            revision: story.revision,
            start: usize::try_from(c["start"].as_u64().unwrap()).unwrap(),
            end: usize::try_from(c["end"].as_u64().unwrap()).unwrap(),
            excerpt: c["excerpt"].as_str().unwrap().to_string(),
        };
        assert!(
            validate_evidence(&display_body(&conn, &story), &ev),
            "citation validates at offsets"
        );
    }
    // A story with no related versions produces no comparison.
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/c','Choir marks its anniversary with a spring concert','Delta',?1,'world',1,8,1)",
            [body_a],
        )
        .unwrap();
    let solo = get_story(&conn, conn.last_insert_rowid()).unwrap();
    assert!(generate_comparison(&conn, &solo).is_none());
}

#[test]
fn s03_comparison_job_runs_and_pins_revision() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let title = "Bridge opens after long crossing debate";
    let body_a = "The bridge opened after a long debate over the crossing. Engineers say the new span will cut travel times in half for the whole region. The debate covered cost and safety for many months.";
    let body_b = "The bridge finally opened, ending a debate that lasted many months. Local officials framed the crossing as a fresh start for the region. Critics noted that the cost grew during the debate.";
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/a',?1,'Alpha',?2,'world',1,10,1)",
            params![title, body_a],
        )
        .unwrap();
    let a = conn.last_insert_rowid();
    conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/b',?1,'Beta',?2,'world',1,9,1)",
            params![title, body_b],
        )
        .unwrap();
    let _b = conn.last_insert_rowid();
    // Raw-SQL seeds bypass insert_story's token maintenance; backfill
    // the index the way migrate() does for pre-index stories.
    backfill_story_tokens(&conn).unwrap();
    enqueue_job(&conn, "comparison", &a.to_string());
    let job = conn
        .query_row("SELECT id FROM jobs WHERE kind='comparison'", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap();
    // No provider configured in the test environment: extractive path.
    assert!(run_one_job(&conn, "test-worker", 100).is_some());
    let cmp = comparison_for(&conn, a, 1);
    assert!(cmp.is_some(), "comparison stored by the worker");
    let cmp = cmp.unwrap();
    assert_eq!(cmp["model"], "extractive");
    assert!(cmp["body"].as_str().unwrap().contains("Alpha:"));
    let done: i64 = conn
        .query_row("SELECT status='done' FROM jobs WHERE id=?1", [job], |r| {
            r.get(0)
        })
        .unwrap();
    assert_ne!(done, 0, "job committed");
    // A correction bumps the revision: the new revision awaits a new
    // comparison; the old one stays pinned to its revision.
    conn.execute("UPDATE stories SET revision=2 WHERE id=?1", [a])
        .unwrap();
    assert!(comparison_for(&conn, a, 2).is_none());
    // F10: the old row stays pinned as data, but comparison_for hides it
    // because the main story's own revision moved (its citation no
    // longer verifies against the store).
    let pinned: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM story_comparisons WHERE story_id=?1 AND revision=1",
            [a],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(pinned, 1, "the old comparison stays pinned as data");
    assert!(
        comparison_for(&conn, a, 1).is_none(),
        "hidden once a cited member revises"
    );
}

#[test]
fn s03_enqueue_head_comparisons_gates_on_cluster_and_state() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let insert = |url: &str, title: &str, source: &str, independent: i64| {
        conn.execute(
                "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES(?1,?2,?3,'body text long enough for the thin floor of comparisons','world',1,5,?4)",
                params![url, title, source, independent],
            )
            .unwrap();
        conn.last_insert_rowid()
    };
    let t1 = "Bridge opens after long crossing debate";
    let t2 = "River festival draws record crowds";
    let t3 = "Transit plans add night bus routes";
    let t4 = "Museum reopens after renovation";
    let story_a = insert("https://ex.com/a", t1, "Alpha", 1);
    let story_b = insert("https://ex.com/b", t1, "Beta", 1); // story_a's independent related
    let story_c = insert("https://ex.com/c", t2, "Gamma", 1);
    let _d = insert("https://ex.com/d", t2, "Delta", 0); // story_c's wire copy: story_c ineligible
    let story_e = insert("https://ex.com/e", t3, "Epsilon", 1);
    let _e2 = insert("https://ex.com/e2", t3, "Zeta", 1); // story_e eligible
    let story_f = insert("https://ex.com/f", t4, "Eta", 1);
    let _f2 = insert("https://ex.com/f2", t4, "Theta", 1); // story_f eligible
    store_comparison(&conn, story_e, 1, "already compared", "extractive", "[]");
    enqueue_job(&conn, "comparison", &story_f.to_string());
    let ids = vec![story_a, story_b, story_c, story_e, story_f];
    start_visit(&conn, &ids, 1);
    let n = enqueue_head_comparisons(&conn, 10);
    assert_eq!(
        n, 2,
        "only story_a and story_b are eligible and unprocessed: {n}"
    );
    let pending: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE kind='comparison' AND status IN ('queued','leased')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        pending, 3,
        "story_a, story_b plus story_f's pre-existing job"
    );
    // The cap bounds a single run.
    assert_eq!(enqueue_head_comparisons(&conn, 0), 0);
}

#[test]
fn s03_visit_comparisons_cover_whole_visit_beyond_first_pages() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let insert = |url: &str, title: &str, source: &str| {
        conn.execute(
                "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES(?1,?2,?3,'body text long enough for the thin floor of comparisons','world',1,5,1)",
                params![url, title, source],
            )
            .unwrap();
        conn.last_insert_rowid()
    };
    let mut ids = Vec::new();
    for i in 0..70 {
        ids.push(insert(
            &format!("https://ex.com/fill{i}"),
            &format!("Z{i}word Q{i}word R{i}word S{i}word"),
            &format!("Src{i}"),
        ));
    }
    let a = insert(
        "https://ex.com/deep-a",
        "Harbor bridge repair finishes early",
        "Alpha",
    );
    let b = insert(
        "https://ex.com/deep-b",
        "Harbor bridge repair finishes early",
        "Beta",
    );
    ids.push(a);
    ids.push(b);
    start_visit(&conn, &ids, 1);
    assert_eq!(enqueue_visit_comparisons(&conn, 10), 2);
    // The pair sits past the old three-page cutoff and is now queued.
    let queued: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE kind='comparison' AND status='queued'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(queued, 2);
}

#[test]
fn source_identity_resolves_registered_urls_and_falls_back() {
    // Explicit `ingest <url>` must attribute stories to the
    // registered source name/topic (live bug 2026-12-30: Gödel's
    // Lost Letter stories landed under the feed URL and topic
    // "world" because the explicit path bypassed the sources
    // lookup the scheduler path uses).
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO sources(name,url,topic) VALUES('Gödel''s Lost Letter','https://rjlipton.wordpress.com/feed/','math')",
            [],
        )
        .unwrap();
    assert_eq!(
        source_identity(&conn, "https://rjlipton.wordpress.com/feed/"),
        ("Gödel's Lost Letter".to_string(), "math".to_string())
    );
    // Unregistered URLs keep the bare-URL/world fallback.
    assert_eq!(
        source_identity(&conn, "https://example.com/feed.xml"),
        (
            "https://example.com/feed.xml".to_string(),
            "world".to_string()
        )
    );
}

#[test]
fn l02_scout_transitions_are_ordered_and_budgeted() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO candidates(name,url,provenance,created,updated) VALUES('X','https://ex.com/x','fixture',1,1)",
            [],
        )
        .unwrap();
    assert!(
        scout_transition(&conn, 1, "trial").is_err(),
        "found cannot jump to trial"
    );
    assert_eq!(
        scout_transition(&conn, 1, "watched").unwrap(),
        "found -> watched"
    );
    assert_eq!(
        scout_transition(&conn, 1, "trial").unwrap(),
        "watched -> trial"
    );
    assert!(
        scout_transition(&conn, 1, "watched").is_err(),
        "trial cannot go back to watched"
    );
    assert_eq!(scout_transition(&conn, 1, "kept").unwrap(), "trial -> kept");
    assert!(scout_transition(&conn, 99, "watched").is_err());
    // Trial budget: promote 10 to trial, next promote refused.
    for i in 0..11 {
        conn.execute(
            "INSERT INTO candidates(name,url,stage,created,updated) VALUES(?1,?2,'watched',1,1)",
            params![format!("c{i}"), format!("https://ex.com/c{i}")],
        )
        .unwrap();
    }
    for id in 2..=11 {
        assert!(
            scout_transition(&conn, id, "trial").is_ok(),
            "trial {id} within budget"
        );
    }
    assert!(
        scout_transition(&conn, 12, "trial").is_err(),
        "trial budget (10) enforced"
    );
}

#[test]
fn l02_provenance_preserved_sweep_reports_coverage_and_watched_budget() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO sources(url,name,topic,enabled) VALUES('https://tech.example/feed','Tech','tech',1)",
            [],
        )
        .unwrap();
    conn.execute(
            "INSERT INTO candidates(name,url,topic,provenance,stage,created,updated) VALUES('Volcano Blog','https://volcano.example/feed','volcanology','linked from trusted source','found',1,1)",
            [],
        )
        .unwrap();
    conn.execute(
            "INSERT INTO candidates(name,url,topic,provenance,stage,created,updated) VALUES('Tech Dup','https://tech2.example/feed','tech','directory','found',1,1)",
            [],
        )
        .unwrap();
    let prov: String = conn
        .query_row("SELECT provenance FROM candidates WHERE id=1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(prov, "linked from trusted source");
    let sweep = scout_sweep(&conn);
    assert_eq!(sweep.len(), 2);
    assert!(sweep[0].4, "volcanology is a new topic");
    assert!(!sweep[1].4, "tech already covered");
    // Watched budget: fill 200, next promotion refused.
    for i in 0..200 {
        conn.execute(
            "INSERT INTO candidates(name,url,stage,created,updated) VALUES(?1,?2,'found',1,1)",
            params![format!("w{i}"), format!("https://ex.com/w{i}")],
        )
        .unwrap();
    }
    for id in 3..=202 {
        assert!(scout_transition(&conn, id, "watched").is_ok());
    }
    conn.execute(
            "INSERT INTO candidates(name,url,stage,created,updated) VALUES('over','https://ex.com/over','found',1,1)",
            [],
        )
        .unwrap();
    assert!(
        scout_transition(&conn, 203, "watched").is_err(),
        "watched budget (200) enforced"
    );
    // User-added sources are untouched by Scout transitions.
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM sources", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn e04_budget_exhaustion_falls_back_to_extractive() {
    let dir = std::env::temp_dir().join(format!("rb-e04x-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let entries = vec![
        ("agent.ask.strategy".into(), "model".into()),
        (
            "model.ask.endpoint".into(),
            "http://127.0.0.1:9292/v1".into(),
        ),
        ("model.ask.daily_limit".into(), "1".into()),
    ];
    assert_eq!(
        resolve_strategy(&entries, &conn, "ask", 100),
        ("model", None)
    );
    assert_eq!(
        resolve_strategy(&entries, &conn, "ask", 100),
        ("extractive", Some("daily budget exhausted"))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e05_enrichment_merges_summary_and_falls_back_without_provider() {
    let body = "Sales rose $1.2 million last year.";
    let summary = "Sales rose $1.2 million last year. Exports hit 40 percent of output.";
    let figures = enrich_figures(body, summary);
    assert_eq!(figures.len(), 2, "summary figure added, duplicate deduped");
    assert!(
        figures
            .iter()
            .all(|f| body.contains(&f.sentence) || summary.contains(&f.sentence))
    );
    let dir = std::env::temp_dir().join(format!("rb-e05enr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let entries = parse_config("agent.figures.strategy = \"model\"\n").0;
    assert_eq!(figures_source(&entries, &conn, 100), "extractive");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deck_summary_says_each_thing_once() {
    let mut s = Story {
        id: 1,
        url: "https://ex.com".into(),
        title: "T".into(),
        summary: "Same opening sentence as the body.".into(),
        body: String::new(),
        source: "S".into(),
        topic: "t".into(),
        lang: "en".into(),
        published: 0,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    // Summary repeats the body opening: no deck.
    assert_eq!(
        deck_summary(&s, "Same opening sentence as the body. More text follows."),
        ""
    );
    // Summary adds something the body does not: deck shows.
    s.summary = "A different lead that the body never states.".into();
    assert_eq!(
        deck_summary(&s, "The body starts somewhere else entirely."),
        "A different lead that the body never states."
    );
}

#[test]
fn t15_research_job_worker_persists_result_and_avoids_duplicates() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://ex.com/a','A','s','First sentence of evidence. More text.','S','world')",
            [],
        )
        .unwrap();
    let job1 = enqueue_research(&conn, 1);
    let job2 = enqueue_research(&conn, 1);
    assert_eq!(job1, job2, "queued research is not duplicated");
    assert!(research_result(&conn, 1).is_none());
    assert_eq!(run_one_job(&conn, "w", now()), Some(job1));
    let res = research_result(&conn, 1).unwrap();
    assert_eq!(res["status"], "done");
    assert!(
        res["answer"]
            .as_str()
            .unwrap()
            .contains("Evidence for revision 1")
    );
    let row = conn
        .query_row::<String, _, _>("SELECT status FROM jobs WHERE id=?1", [job1], |r| r.get(0))
        .unwrap();
    assert_eq!(row, "done");
    // Research on a missing story is rejected and creates no queued job.
    assert_eq!(run_one_job(&conn, "w2", now()), None);
    assert!(JS.contains("function askSheet") && JS.contains("function researchSheet"));
    assert!(JS.contains("'/api/research/'"));
}

#[test]
fn g13_requeue_leases_returns_own_and_fails_exhausted() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // Lease rows with a far-future expiry, so only the shutdown helper
    // (not lease expiry) can move them.
    let lease = |id: i64, owner: &str, attempts: i64| {
        conn.execute(
            "INSERT INTO jobs(id,kind,payload,status,lease_owner,lease_until,attempts,created) \
                 VALUES(?1,'summary','p','leased',?2,99999999999,?3,0)",
            params![id, owner, attempts],
        )
        .unwrap();
    };
    lease(1, "job-worker:4242", 1); // own process, attempts left
    lease(2, "scheduler:4242", MAX_JOB_ATTEMPTS); // own, attempts used up
    lease(3, "worker", 1); // CLI owner, not ours
    lease(4, "job-worker:9999", 1); // another process, not ours
    let (requeued, failed) = requeue_leases(&conn, ":4242", 1000);
    assert_eq!((requeued, failed), (1, 1));
    let row = |id: i64| -> (String, Option<String>, String) {
        conn.query_row(
            "SELECT status, lease_owner, last_error FROM jobs WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
    };
    assert_eq!(
        row(1),
        ("queued".into(), None, String::new()),
        "own lease requeued"
    );
    assert_eq!(
        row(2),
        (
            "failed".into(),
            None,
            "process shut down with attempts exhausted".to_string()
        ),
        "exhausted lease failed WITH a recorded reason: a shutdown kill must \
         not leave doctor guessing (live DB had 29 reasonless failures)"
    );
    assert_eq!(row(3).0, "leased", "CLI owner untouched");
    assert_eq!(row(4).0, "leased", "other process untouched");
    // A second pass is a no-op: nothing of ours is left leased.
    assert_eq!(requeue_leases(&conn, ":4242", 1001), (0, 0));
}

#[test]
fn token_index_finds_exactly_three_shared_tokens_but_not_two() {
    // The candidate query uses HAVING COUNT >= 3, the same-event rule's
    // ">= 3 shared tokens" floor. Pin the exact boundary: a story sharing
    // exactly 3 title tokens (Jaccard 3/5 = 0.6, different sources) is
    // related; one sharing 2 stays separate. An under-inclusive index
    // (>= 4) would silently drop the 3-token pair, so this fails if the
    // floor drifts in either direction.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let seed = |url: &str, title: &str, source: &str| -> i64 {
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES(?1,?2,?3,?4,'world',1,10,1)",
            params![url, title, source, "A stored body long enough to clear the thin-source guards for unrelated stories. "],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    let a = seed("https://ex.com/a", "alpha beta gamma delta", "Alpha");
    // Shares exactly alpha beta gamma (3 tokens); Jaccard 3/5 = 0.6.
    let three = seed("https://ex.com/three", "alpha beta gamma epsilon", "Beta");
    // Shares only alpha beta (2 tokens): below the floor.
    let two = seed("https://ex.com/two", "alpha beta zeta eta", "Gamma");
    backfill_story_tokens(&conn).unwrap();
    let sa = get_story(&conn, a).unwrap();
    let found: Vec<i64> = related_versions_same(&conn, &sa, &model_same_set(&conn))
        .iter()
        .map(|s| s.id)
        .collect();
    assert!(
        found.contains(&three),
        "exactly-3 shared tokens are related: {found:?}"
    );
    assert!(
        !found.contains(&two),
        "2 shared tokens stay separate: {found:?}"
    );
}

#[test]
fn t08_clusters_same_event_keeps_different_events_apart_and_counts_independent() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let add = |url: &str, title: &str, source: &str, independent: i64| -> i64 {
        conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,independent) VALUES(?1,?2,'s','b',?3,'world',100,10,?4)",
                params![url, title, source, independent],
            )
            .unwrap();
        conn.last_insert_rowid()
    };
    let moon = add(
        "https://a.example/moon",
        "Moon landing anniversary prompts new look at lunar samples",
        "Wire A",
        1,
    );
    let copy = add(
        "https://b.example/moon",
        "Moon landing anniversary prompts new look at lunar samples",
        "Copy B",
        0,
    );
    let bus = add(
        "https://a.example/bus",
        "City unveils quieter bus fleet after neighbourhood trial",
        "Wire A",
        1,
    );
    let river = add(
        "https://a.example/river",
        "River festival draws record crowds",
        "Wire A",
        1,
    );
    let other = add(
        "https://c.example/moon",
        "Lunar landing anniversary brings fresh look at moon samples",
        "Paper C",
        1,
    );
    // Raw-SQL seeds bypass insert_story's token maintenance; backfill
    // the index the way migrate() does for pre-index stories.
    backfill_story_tokens(&conn).unwrap();
    let sm = get_story(&conn, moon).unwrap();
    let related: Vec<i64> = related_versions(&conn, &sm).iter().map(|s| s.id).collect();
    assert!(related.contains(&copy) && related.contains(&other));
    assert!(!related.contains(&bus) && !related.contains(&river));
    assert!(!same_event(
        &get_story(&conn, bus).unwrap(),
        &get_story(&conn, river).unwrap()
    ));
    let why_text = why_clustered(
        &sm,
        &related_versions_same(&conn, &sm, &model_same_set(&conn)),
        None,
    );
    assert!(
        why_text.contains("Reported by 2 independent sources"),
        "{why_text}"
    );
    let kept: Vec<i64> = dedupe_versions(&conn, load_stories_sorted(&conn))
        .iter()
        .map(|s| s.id)
        .collect();
    assert!(kept.contains(&bus) && kept.contains(&river));
    let moon_versions = [moon, copy, other]
        .iter()
        .filter(|id| kept.contains(id))
        .count();
    assert_eq!(moon_versions, 1, "one feed card per event");
    let html = related_html(&related_versions_same(&conn, &sm, &model_same_set(&conn)));
    assert!(html.contains("Copy B") && html.contains("revision 1"));
}

#[test]
fn s05_cluster_seam_loose_floor_cache_and_merge() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // Canonical key is order-independent.
    assert_eq!(
        cluster_key("https://b/2", "https://a/1"),
        "https://a/1|https://b/2"
    );
    // Strict verdict parse: only {"same": bool} counts, anything else
    // retries instead of caching a guess.
    assert_eq!(parse_cluster_verdict("{\"same\": true}"), Some(true));
    assert_eq!(parse_cluster_verdict("{\"same\": false}"), Some(false));
    assert_eq!(parse_cluster_verdict("not json"), None);
    assert_eq!(parse_cluster_verdict("{\"other\": 1}"), None);

    let now_ts = now();
    let add = |url: &str, title: &str, source: &str| -> i64 {
        conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,independent) VALUES(?1,?2,'s','b',?3,'world',?4,10,1)",
                params![url, title, source, now_ts],
            )
            .unwrap();
        conn.last_insert_rowid()
    };
    // Near-miss pair: different sources, exactly 2 shared meaningful
    // tokens, below the token rule's floor (that is the seam's point).
    let story_a = add(
        "https://a.example/meta",
        "Meta AI chief apologizes for calling humans stupid",
        "Source A",
    );
    let story_b = add(
        "https://b.example/meta",
        "Meta AI boss apologises over slur call against staff",
        "Source B",
    );
    let sa = get_story(&conn, story_a).unwrap();
    let sb = get_story(&conn, story_b).unwrap();
    assert!(
        !same_event(&sa, &sb),
        "fixture must sit below the token rule"
    );
    // No judgment yet: both survive dedupe, and the pair is a candidate.
    let kept: Vec<i64> = dedupe_versions(&conn, load_stories_sorted(&conn))
        .iter()
        .map(|s| s.id)
        .collect();
    assert!(kept.contains(&story_a) && kept.contains(&story_b));
    let cands = cluster_candidates(&conn, 10, 250, now_ts);
    assert!(
        cands.contains(&(story_a, story_b)) || cands.contains(&(story_b, story_a)),
        "loose-floor pair is a candidate: {cands:?}"
    );
    // A pending cluster job takes the pair out of the candidate pool.
    enqueue_job(&conn, "cluster", &cluster_key(&sa.url, &sb.url));
    assert!(
        !cluster_candidates(&conn, 10, 250, now_ts)
            .iter()
            .any(|(x, y)| (*x == story_a && *y == story_b) || (*x == story_b && *y == story_a))
    );
    // Cache a "same" verdict: dedupe merges to one card and the story
    // view lists the other version.
    store_cluster_judgment(&conn, &sa.url, &sb.url, true, "test-model");
    assert!(model_same_set(&conn).contains(&cluster_key(&sa.url, &sb.url)));
    let kept2: Vec<i64> = dedupe_versions(&conn, load_stories_sorted(&conn))
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(kept2.len(), 1, "model-same pair merges to one card");
    let rel = related_versions(&conn, &get_story(&conn, story_a).unwrap());
    assert!(
        rel.iter().any(|o| o.id == story_b),
        "related lists the version"
    );
    // Judged pairs never re-enter the candidate pool.
    assert!(
        !cluster_candidates(&conn, 10, 250, now_ts)
            .iter()
            .any(|(x, y)| (*x == story_a && *y == story_b) || (*x == story_b && *y == story_a))
    );
}

#[test]
fn cluster_retry_reoffers_earlier_day_failures_outside_the_scan_window() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_ts = now();
    let day_start = now_ts.div_euclid(86_400) * 86_400;
    let yesterday = day_start - 3600;
    let add = |url: &str, title: &str, source: &str| -> i64 {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,independent) VALUES(?1,?2,'s','b',?3,'world',?4,10,1)",
            params![url, title, source, now_ts],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    // Loose-floor pair: exactly 2 shared meaningful tokens (below the
    // same_event floor of 3), different sources.
    let a = add(
        "https://a.example/retry",
        "alpha beta gamma delta epsilon",
        "Source A",
    );
    let b = add(
        "https://b.example/retry",
        "alpha beta zeta eta theta",
        "Source B",
    );
    let key = cluster_key("https://a.example/retry", "https://b.example/retry");
    assert!(
        !same_event(&get_story(&conn, a).unwrap(), &get_story(&conn, b).unwrap()),
        "fixture must sit below the token rule"
    );
    // The pair's job failed yesterday: an outage victim.
    conn.execute(
        "INSERT INTO jobs(kind,payload,status,created) VALUES('cluster',?1,'failed',?2)",
        params![key, yesterday],
    )
    .unwrap();
    // scan=1: the ranked window holds one story, so the scan alone can
    // never pair them. The retry pass must re-offer the pair.
    let pair = |c: &[(i64, i64)]| {
        c.iter()
            .any(|(x, y)| (*x == a && *y == b) || (*x == b && *y == a))
    };
    assert!(
        pair(&cluster_candidates(&conn, 10, 1, now_ts)),
        "earlier-day failure is re-offered outside the window"
    );
    // A failure from today is owned by the pending set: not re-offered
    // until the day boundary refreshes the budget.
    conn.execute(
        "UPDATE jobs SET created=?1 WHERE kind='cluster'",
        params![day_start + 60],
    )
    .unwrap();
    assert!(
        !pair(&cluster_candidates(&conn, 10, 1, now_ts)),
        "same-day failure waits for the day boundary"
    );
    // Back to yesterday, but now judged: a cached verdict wins.
    conn.execute(
        "UPDATE jobs SET created=?1 WHERE kind='cluster'",
        params![yesterday],
    )
    .unwrap();
    store_cluster_judgment(
        &conn,
        "https://a.example/retry",
        "https://b.example/retry",
        false,
        "test-model",
    );
    assert!(
        !pair(&cluster_candidates(&conn, 10, 1, now_ts)),
        "judged pairs never re-enter"
    );
    // Un-judge is not a thing; drop the judgment and the stories instead:
    // a story gone from the store is not re-offered.
    conn.execute("DELETE FROM cluster_judgments WHERE key=?1", params![key])
        .unwrap();
    conn.execute("DELETE FROM stories WHERE id IN (?1, ?2)", params![a, b])
        .unwrap();
    assert!(
        !pair(&cluster_candidates(&conn, 10, 1, now_ts)),
        "deleted stories are not re-offered"
    );
}

#[test]
fn cluster_retry_pairs_rank_after_the_scan_picks() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_ts = now();
    let day_start = now_ts.div_euclid(86_400) * 86_400;
    let yesterday = day_start - 3600;
    let add = |url: &str, title: &str, source: &str, published: i64| -> i64 {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,independent) VALUES(?1,?2,'s','b',?3,'world',?4,10,1)",
            params![url, title, source, published],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    // In-window loose-floor pair (2 shared tokens), published now.
    let a = add(
        "https://a.example/win",
        "kilo lima papa juliet quebec",
        "Source A",
        now_ts,
    );
    let b = add(
        "https://b.example/win",
        "kilo lima mike november oscar",
        "Source B",
        now_ts,
    );
    // Out-of-window pair: published older, so the scan window (top 2 by
    // significance then recency) holds only (a, b).
    let c = add(
        "https://c.example/old",
        "alpha beta gamma delta epsilon",
        "Source C",
        now_ts - 5 * 86_400,
    );
    let d = add(
        "https://d.example/old",
        "alpha beta zeta eta theta",
        "Source D",
        now_ts - 5 * 86_400,
    );
    conn.execute(
        "INSERT INTO jobs(kind,payload,status,created) VALUES('cluster',?1,'failed',?2)",
        params![
            cluster_key("https://c.example/old", "https://d.example/old"),
            yesterday
        ],
    )
    .unwrap();
    let cands = cluster_candidates(&conn, 10, 2, now_ts);
    assert_eq!(cands.len(), 2, "scan pick plus one retry pair: {cands:?}");
    let first = cands[0];
    let second = cands[1];
    assert!(
        (first == (a, b)) || (first == (b, a)),
        "the ranked scan pick leads: {cands:?}"
    );
    assert!(
        (second == (c, d)) || (second == (d, c)),
        "the retry pair follows it: {cands:?}"
    );
}

#[test]
fn cluster_retry_pool_is_bounded() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_ts = now();
    let day_start = now_ts.div_euclid(86_400) * 86_400;
    let yesterday = day_start - 3600;
    // 31 distinct loose-floor pairs, all failed before today. The retry
    // pool is capped at CLUSTER_RETRY_PAIR_CAP, so one more than the cap
    // is dropped even though every pair is eligible.
    for i in 0..31 {
        let ua = format!("https://a{i:02}.example/x");
        let ub = format!("https://b{i:02}.example/x");
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,independent) VALUES(?1,'alpha beta gamma delta','s','b','SA','world',?2,10,1)",
            params![ua, now_ts],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,independent) VALUES(?1,'alpha beta zeta eta theta','s','b','SB','world',?2,10,1)",
            params![ub, now_ts],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO jobs(kind,payload,status,created) VALUES('cluster',?1,'failed',?2)",
            params![cluster_key(&ua, &ub), yesterday],
        )
        .unwrap();
    }
    // scan=1: nothing comes from the ranked scan; all come from the retry
    // pool, which stops at the cap.
    let cands = cluster_candidates(&conn, 100, 1, now_ts);
    assert_eq!(
        cands.len(),
        CLUSTER_RETRY_PAIR_CAP,
        "the retry pool is bounded even with more failed pairs than the cap"
    );
}

#[test]
fn s05_cluster_candidates_skip_same_source_thin_and_strong_pairs() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_ts = now();
    let add = |url: &str, title: &str, source: &str| -> i64 {
        conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,independent) VALUES(?1,?2,'s','b',?3,'world',?4,10,1)",
                params![url, title, source, now_ts],
            )
            .unwrap();
        conn.last_insert_rowid()
    };
    // Same source is never a candidate (corroboration is per-source).
    let one = add(
        "https://a.example/x",
        "Senate passes funding bill after marathon session",
        "Src",
    );
    let two = add(
        "https://b.example/x",
        "Senate passes funding bill after marathon session",
        "Src",
    );
    // Thin title: fewer than 3 meaningful tokens, skipped.
    let thin = add("https://c.example/x", "Big news today", "Src");
    // Strong pair: the token rule already merges it, no model needed.
    let moon1 = add(
        "https://d.example/y",
        "Moon landing anniversary prompts new look at lunar samples",
        "Src2",
    );
    let moon2 = add(
        "https://e.example/y",
        "Moon landing anniversary prompts new look at lunar samples",
        "Src3",
    );
    let cands = cluster_candidates(&conn, 10, 250, now_ts);
    let has = |x: i64, y: i64| {
        cands
            .iter()
            .any(|(p, q)| (*p == x && *q == y) || (*p == y && *q == x))
    };
    assert!(!has(one, two), "same-source pair skipped");
    assert!(!has(one, thin), "thin title skipped");
    assert!(!has(moon1, moon2), "token-rule pair skipped (same_event)");
}

#[test]
fn s05_cluster_enqueue_respects_daily_budget() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_ts = now();
    // budget_claims.day stores the day NUMBER (now.div_euclid(86_400)),
    // matching claim_budget/health_checks, not a timestamp.
    let day = now_ts.div_euclid(86_400);
    let add = |url: &str, title: &str, source: &str| {
        conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,independent) VALUES(?1,?2,'s','b',?3,'world',?4,10,1)",
                params![url, title, source, now_ts],
            )
            .unwrap();
    };
    // Three loose-floor pairs, each sharing exactly 2 meaningful tokens
    // (below the token rule), with disjoint vocabularies so no cross pair
    // qualifies. Three candidate pairs for the enqueue path.
    add("https://a1.example/x", "kettle prize mountain", "Src1");
    add("https://a2.example/x", "kettle prize valley", "Src2");
    add("https://b1.example/x", "anchor velvet canyon", "Src3");
    add("https://b2.example/x", "anchor velvet coastal", "Src4");
    add("https://c1.example/x", "timber harbor meadow", "Src5");
    add("https://c2.example/x", "timber harbor plateau", "Src6");
    let entries = vec![
        ("agent.cluster.strategy".into(), "model".into()),
        ("model.cluster.daily_limit".into(), "10".into()),
    ];
    let n_jobs = |c: &Connection| -> i64 {
        c.query_row("SELECT COUNT(*) FROM jobs WHERE kind='cluster'", [], |r| {
            r.get(0)
        })
        .unwrap()
    };

    // Fresh budget: every candidate pair is enqueued.
    assert_eq!(
        enqueue_cluster_judgments_with(&conn, 10, &entries, now_ts),
        3,
        "fresh budget enqueues every candidate pair"
    );
    assert_eq!(n_jobs(&conn), 3);
    conn.execute("DELETE FROM jobs", []).unwrap();

    // Spent budget: nothing is enqueued, and the pairs are NOT marked
    // failed — they stay candidates so a refreshed budget picks them up.
    conn.execute(
        "INSERT INTO budget_claims(task,day,used) VALUES('cluster',?1,10)",
        params![day],
    )
    .unwrap();
    assert_eq!(
        enqueue_cluster_judgments_with(&conn, 10, &entries, now_ts),
        0,
        "spent budget enqueues nothing"
    );
    assert_eq!(n_jobs(&conn), 0, "no job is created to fail later");
    assert_eq!(
        cluster_candidates(&conn, 10, 250, now_ts).len(),
        3,
        "skipped pairs stay candidates"
    );

    // Partial budget (8 of 10 spent): the batch shrinks to the 2 remaining
    // units even though the cap is 10 and 3 pairs are available.
    conn.execute("DELETE FROM budget_claims", []).unwrap();
    conn.execute(
        "INSERT INTO budget_claims(task,day,used) VALUES('cluster',?1,8)",
        params![day],
    )
    .unwrap();
    assert_eq!(
        enqueue_cluster_judgments_with(&conn, 10, &entries, now_ts),
        2,
        "enqueue is capped by the remaining budget"
    );
    assert_eq!(n_jobs(&conn), 2);
}

#[test]
fn t18_plain_text_decodes_entities_and_keeps_plain_comparisons() {
    assert_eq!(
        plain_text("Explains:&nbsp;Let <p>writers</p> untangle &amp; explain &#8217;it&#8217;."),
        "Explains: Let writers untangle & explain ’it’."
    );
    assert_eq!(strip_tags("x < 5 and y > 2"), "x < 5 and y > 2");
    assert_eq!(strip_tags("<b>bold</b> text"), "bold text");
    let p = paragraphs("First&nbsp;para\n\n<p>Second &#8230; para</p>");
    assert!(!p.contains("&nbsp;") && !p.contains("&lt;p&gt;"));
    assert!(p.contains("First para") && p.contains("Second … para"));
    // Cleanup touches only dirty rows and keeps FTS searchable.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://ex.com/a','Title','<p>sum</p>','Body&nbsp;with <p>tags</p>','S','world')",
            [],
        )
        .unwrap();
    let id: i64 = conn
        .query_row(
            "SELECT id FROM stories WHERE url='https://ex.com/a'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    conn.execute(
            "INSERT INTO stories_fts(rowid,title,summary,body) VALUES(?1,'Title','<p>sum</p>','Body&nbsp;with <p>tags</p>')",
            [id],
        )
        .unwrap();
    assert_eq!(cleanup_stored_text(&conn), 1);
    assert_eq!(cleanup_stored_text(&conn), 0);
    let (body, summary): (String, String) = conn
        .query_row("SELECT body,summary FROM stories WHERE id=?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(body, "Body with tags");
    assert_eq!(summary, "sum");
    assert!(search_fts(&conn, "tags", 10).contains(&id));
}

#[test]
fn w05_concurrent_claims_hand_out_one_job_once() {
    let dir = std::env::temp_dir().join(format!("rb-w05race-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let db = dir.join("t.sqlite3");
    {
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        enqueue_job(&conn, "ping", "");
    }
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = ["w1", "w2"]
        .into_iter()
        .map(|owner| {
            let db = db.clone();
            let barrier = std::sync::Arc::clone(&barrier);
            std::thread::spawn(move || {
                let conn = Connection::open(&db).unwrap();
                conn.busy_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
                barrier.wait();
                claim_job(&conn, owner, 100)
            })
        })
        .collect();
    let claimed: Vec<Option<i64>> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(
        claimed.iter().filter(|c| c.is_some()).count(),
        1,
        "exactly one worker claims the single job: {claimed:?}"
    );
    let conn = Connection::open(&db).unwrap();
    let (attempts, status): (i64, String) = conn
        .query_row("SELECT attempts,status FROM jobs WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(attempts, 1);
    assert_eq!(status, "leased");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn w05_job_lease_reclaim_and_stale_reject() {
    let conn = Connection::open_in_memory().unwrap();
    let _ = conn.execute_batch(SCHEMA);
    // 'ping' keeps the default 60 s lease, so the reclaim timings below
    // stay meaningful; per-kind lease lengths are pinned separately by
    // w05_lease_covers_the_kind_worst_case.
    conn.execute("INSERT INTO jobs(kind,created) VALUES('ping',1)", [])
        .unwrap();
    let id = claim_job(&conn, "worker-a", 100).unwrap();
    assert!(claim_job(&conn, "worker-b", 110).is_none()); // leased, not stale yet
    let id2 = claim_job(&conn, "worker-b", 200).unwrap(); // lease expired at 160
    assert_eq!(id, id2);
    assert!(!commit_job(&conn, id, "worker-a", 210)); // stale owner rejected
    assert!(commit_job(&conn, id, "worker-b", 210));
    assert!(!commit_job(&conn, id, "worker-b", 220)); // idempotent: already done
}

#[test]
fn w05_lease_covers_the_kind_worst_case() {
    // A flat 60 s lease was shorter than a legitimate model run (one
    // call allows 120 s plus a 10 s model-name lookup), so slow runs
    // were reclaimed mid-flight, re-run (spending the budget twice) and
    // then failed their stale commit. T51 generalises this: each kind's
    // lease is computed from the config bounds that constrain it, so the
    // composite worst cases (comparison's two article fetches, ingest's
    // feed sweep) are covered too. Crash recovery is unchanged (claim
    // reclaims an expired lease, health flags one past expiry + 120 s).
    //
    // Pure formula: model kinds, comparison, article, ingest, defaults.
    assert_eq!(lease_secs_for("research", 65, 60), 150);
    assert_eq!(lease_secs_for("summary", 65, 60), 150);
    assert_eq!(lease_secs_for("cluster", 65, 60), 150);
    // comparison: two article fetches (10 s robots + timeout each) + model.
    assert_eq!(lease_secs_for("comparison", 0, 60), 290); // 2*70+150
    assert_eq!(lease_secs_for("comparison", 0, 5), 180); // 2*15+150
    assert_eq!(lease_secs_for("comparison", 0, 200), 450); // clamped high
    // The 150 floor is the model-call allowance itself; the formula never
    // dips below it for a non-negative timeout (minimum is 2*10+150=170).
    assert_eq!(lease_secs_for("comparison", 0, 0), 170);
    // article: one fetch (10 s robots + timeout), floored at 90.
    assert_eq!(lease_secs_for("article", 0, 60), 90); // max(70, 90)
    assert_eq!(lease_secs_for("article", 0, 5), 90); // max(15, 90)
    // ingest: ceil(feed_count/3) feeds per worker * timeout + 60.
    assert_eq!(lease_secs_for("ingest", 65, 60), 1380); // 22*60+60
    assert_eq!(lease_secs_for("ingest", 65, 20), 500); // 22*20+60
    assert_eq!(lease_secs_for("ingest", 3, 60), 120); // 1*60+60
    assert_eq!(lease_secs_for("ingest", 0, 60), 60); // no feeds
    // Defaults for ping and unknown kinds.
    assert_eq!(lease_secs_for("ping", 65, 60), 60);
    assert_eq!(lease_secs_for("bogus", 65, 60), 60);

    // claim_job applies the formula with the live feed count and timeout.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000;
    let timeout = ingest_limits().0;
    // Two enabled sources: the ingest lease sees feed_count = 2.
    conn.execute(
        "INSERT INTO sources(name,url,enabled) VALUES('a','https://a.example/feed',1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sources(name,url,enabled) VALUES('b','https://b.example/feed',1)",
        [],
    )
    .unwrap();
    let feed_count = 2;
    for kind in [
        "research",
        "summary",
        "cluster",
        "comparison",
        "article",
        "ingest",
        "ping",
    ] {
        conn.execute("DELETE FROM jobs", []).unwrap();
        conn.execute("INSERT INTO jobs(kind,created) VALUES(?1,1)", [kind])
            .unwrap();
        let id = claim_job(&conn, "worker-a", now).unwrap();
        let lease_until: i64 = conn
            .query_row("SELECT lease_until FROM jobs WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            lease_until - now,
            lease_secs_for(kind, feed_count, timeout),
            "lease for kind {kind}"
        );
    }
}

#[test]
fn w05_worker_claims_ingest_and_commits_as_owner() {
    let dir = std::env::temp_dir().join(format!("rb-w05w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let id = enqueue_job(&conn, "ingest", "");
    assert_eq!(id, 1);
    assert_eq!(claim_job(&conn, "w1", 100), Some(1));
    assert!(
        !commit_job(&conn, 1, "w2", 110),
        "non-owner commit rejected"
    );
    assert!(commit_job(&conn, 1, "w1", 110));
    let status: String = conn
        .query_row("SELECT status FROM jobs WHERE id=1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "done");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn w05_worker_run_retries_unknown_kinds_then_marks_failed() {
    let dir = std::env::temp_dir().join(format!("rb-w05run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let ping = enqueue_job(&conn, "ping", "");
    let boom = enqueue_job(&conn, "boom", "");
    assert_eq!(run_one_job(&conn, "w1", 100), Some(ping));
    assert_eq!(
        conn.query_row("SELECT status FROM jobs WHERE id=?1", [ping], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "done"
    );
    // Each retry waits out its backoff window (60 s, then 120 s), so the
    // clock advances between attempts.
    let mut now = 100;
    let mut wait = JOB_RETRY_BACKOFF_SECS;
    let mut last_now = now;
    for _ in 0..3 {
        last_now = now;
        assert_eq!(run_one_job(&conn, "w1", now), Some(boom));
        // Requeue clears the lease so the next round can claim it.
        assert!(
            conn.query_row(
                "SELECT lease_owner IS NULL FROM jobs WHERE id=?1",
                [boom],
                |r| r.get::<_, i64>(0)
            )
            .unwrap()
                == 1
                || conn
                    .query_row("SELECT status FROM jobs WHERE id=?1", [boom], |r| r
                        .get::<_, String>(0))
                    .unwrap()
                    == "failed"
        );
        now += wait;
        wait *= 2;
    }
    assert_eq!(
        conn.query_row("SELECT status FROM jobs WHERE id=?1", [boom], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "failed"
    );
    let done_at: i64 = conn
        .query_row("SELECT done_at FROM jobs WHERE id=?1", [boom], |r| r.get(0))
        .unwrap();
    assert_eq!(done_at, last_now, "failed jobs record when they failed");
    assert_eq!(run_one_job(&conn, "w1", now), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn w05_stale_lease_reclaimed_after_crash_between_claim_and_commit() {
    let dir = std::env::temp_dir().join(format!("rb-w05c-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let id = enqueue_job(&conn, "ping", "");
    assert_eq!(claim_job(&conn, "w1", 100), Some(id));
    // Worker dies after claiming, before committing: 'ping' keeps the
    // default 60 s lease (expires at 160), so a later worker may
    // reclaim and the dead owner can no longer commit.
    assert_eq!(claim_job(&conn, "w2", 161), Some(id));
    assert!(
        !commit_job(&conn, id, "w1", 170),
        "dead owner must not commit"
    );
    assert!(commit_job(&conn, id, "w2", 170));
    let attempts: i64 = conn
        .query_row("SELECT attempts FROM jobs WHERE id=?1", [id], |r| r.get(0))
        .unwrap();
    assert_eq!(attempts, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn c4_stale_owner_cannot_fail_or_commit_a_reclaimed_job() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let id = enqueue_job(&conn, "summary", "1");
    assert_eq!(claim_job(&conn, "w1", 100), Some(id));
    // Model kinds lease 150 s (expires at 250); w2 reclaims after expiry.
    assert_eq!(claim_job(&conn, "w2", 251), Some(id));
    assert!(
        !fail_job(&conn, id, "w1", 255, MAX_JOB_ATTEMPTS, "stale owner"),
        "stale owner cannot requeue/fail a job reclaimed by w2"
    );
    let (status, owner, attempts): (String, String, i64) = conn
        .query_row(
            "SELECT status, COALESCE(lease_owner,''), attempts FROM jobs WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (status.as_str(), owner.as_str(), attempts),
        ("leased", "w2", 2)
    );
    // Exhausting attempts sets failed + done_at; the stale owner still
    // cannot touch it.
    assert!(fail_job(&conn, id, "w2", 260, 2, "exhausted"));
    let (status, done_at, owner): (String, i64, String) = conn
        .query_row(
            "SELECT status, done_at, COALESCE(lease_owner,'') FROM jobs WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (status.as_str(), done_at, owner.as_str()),
        ("failed", 260, "")
    );
    assert!(!fail_job(
        &conn,
        id,
        "w1",
        270,
        MAX_JOB_ATTEMPTS,
        "stale owner"
    ));
}

#[test]
fn card_lede_prefers_the_stored_gist_and_falls_back() {
    let s = Story {
        id: 8,
        url: "https://ex.com".into(),
        title: "T".into(),
        summary: "The publisher's own summary line goes here.".into(),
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
    // With a gist, the card leads with it, tighter than the publisher line.
    let with = card_with_gist(&s, 0, false, Some("A grounded fact line for the card."));
    assert!(
        with.contains("A grounded fact line for the card."),
        "{with}"
    );
    assert!(!with.contains("publisher's own summary"), "{with}");
    // Without one, the publisher's summary leads as before.
    let without = card_with_gist(&s, 0, false, None);
    assert!(without.contains("publisher's own summary"), "{without}");
    // An empty gist falls back rather than rendering an empty lede.
    let empty = card_with_gist(&s, 0, false, Some("   "));
    assert!(empty.contains("publisher's own summary"), "{empty}");
}

#[test]
fn m02_slice_summaries_split_multilingual_and_uncertainty() {
    let suite = json!({"name": "ask-v1", "prompt_version": "ask@1", "schema_version": "1", "scorer_version": "1",
    "cases": [
        {"id": "fr1", "split": "dev", "role": "ask", "slice": "multilingual", "license": "synthetic", "annotations": {"should_abstain": false, "keywords": ["ciel"], "citations": ["s1"]}},
        {"id": "u1", "split": "dev", "role": "ask", "slice": "uncertainty", "license": "synthetic", "annotations": {"should_abstain": true, "keywords": [], "citations": []}},
        {"id": "g1", "split": "dev", "role": "ask", "license": "synthetic", "annotations": {"should_abstain": false, "keywords": ["sky"], "citations": ["s1"]}}
    ]});
    let cands = json!({"candidates": [{"model": "rec", "provider": "local"}]});
    let report = build_report(&suite, &cands);
    let slices = report["slice_summaries"].as_array().unwrap();
    let names: Vec<&str> = slices.iter().filter_map(|s| s["slice"].as_str()).collect();
    assert!(
        names.contains(&"multilingual")
            && names.contains(&"uncertainty")
            && names.contains(&"general")
    );
    assert_eq!(slices.len(), 3);
}

#[test]
fn e04_budget_claims_are_atomic_and_per_task() {
    let db = TempDb::new("e04b");
    let conn = Connection::open(db.path()).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    assert_eq!(claim_budget(&conn, "ask", 2, 1_760_000_000), Some(1));
    assert_eq!(claim_budget(&conn, "ask", 2, 1_760_000_000), Some(2));
    assert_eq!(claim_budget(&conn, "ask", 2, 1_760_000_000), None);
    assert_eq!(claim_budget(&conn, "research", 2, 1_760_000_000), Some(1));
    assert_eq!(
        claim_budget(&conn, "ask", 2, 1_760_000_000 + 86_400),
        Some(1)
    );
}

#[test]
fn task_budget_helpers_share_one_limit_parser() {
    // One source of truth for the daily cap: a configured positive value
    // wins; missing, zero or unparseable values fall back to the code
    // default. The used query counts only the current UTC day's claims,
    // matching claim_budget's day boundary.
    let entries = vec![
        ("model.summary.daily_limit".to_string(), "500".to_string()),
        ("model.ask.daily_limit".to_string(), "0".to_string()),
        ("model.research.daily_limit".to_string(), "oops".to_string()),
    ];
    assert_eq!(task_daily_limit(&entries, "summary"), 500);
    assert_eq!(task_daily_limit(&entries, "ask"), 10);
    assert_eq!(task_daily_limit(&entries, "research"), 10);
    assert_eq!(task_daily_limit(&entries, "cluster"), 10);
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 20_818 * 86_400 + 43_200;
    let day = now.div_euclid(86_400);
    assert_eq!(task_budget_used(&conn, "summary", now), 0);
    conn.execute(
        "INSERT INTO budget_claims(task,day,used) VALUES('summary',?1,7)",
        [day],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO budget_claims(task,day,used) VALUES('summary',?1,99)",
        [day - 1],
    )
    .unwrap();
    assert_eq!(task_budget_used(&conn, "summary", now), 7);
    assert_eq!(task_budget_remaining(&conn, "summary", &entries, now), 493);
    // The health line shows configured-or-used tasks as used/limit and
    // omits the rest; a DB with no claims and no config has no line.
    let line = health_budget_line(&conn, &entries, now).unwrap();
    assert!(line.contains("summary=7/500"), "{line}");
    assert!(line.contains("ask=0/10"), "{line}");
    assert!(line.contains("research=0/10"), "{line}");
    assert!(
        !line.contains("cluster"),
        "unconfigured, unused tasks omitted: {line}"
    );
    let empty = Connection::open_in_memory().unwrap();
    empty.execute_batch(SCHEMA).unwrap();
    assert!(health_budget_line(&empty, &[], now).is_none());
}

#[test]
fn f3_quiet_grounding_line_replaces_aggregate_passages_list() {
    // F3: the aggregate "Passages it rests on" details confused readers
    // (the article is right below the gist panel). The quiet line keeps
    // the grounding signal; a small inline disclosure keeps the audit
    // trail; citations stay stored either way.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,topic,body,significance,published,revision) VALUES('https://ex.com/f3','F3','world','F3 body text',5,1,1)",
        [],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    let s = get_story(&conn, id).unwrap();
    // No citations: no quiet line, no list.
    store_summary(
        &conn,
        id,
        1,
        "A grounded gist sentence.",
        "strata-test",
        "[]",
    );
    let html = gist_html(&conn, &s, false);
    assert!(
        !html.contains("checked-line"),
        "no grounding line when nothing was checked: {html}"
    );
    assert!(!html.contains("Passages it rests on"));
    // With citations: quiet line + small disclosure, aggregate gone.
    store_summary(
        &conn,
        id,
        1,
        "A grounded gist sentence.",
        "strata-test",
        r#"[{"story_id":1,"revision":1,"start":0,"end":11,"excerpt":"A grounded","checked":true}]"#,
    );
    let html = gist_html(&conn, &s, false);
    assert!(
        html.contains("Checked against the original text."),
        "quiet line: {html}"
    );
    assert!(html.contains("show passages"), "quiet disclosure: {html}");
    assert!(
        !html.contains("Passages it rests on"),
        "aggregate list removed: {html}"
    );
    assert!(
        html.contains("<blockquote><a href=\"https://ex.com/f3\""),
        "the passage still links to the publisher inside the disclosure: {html}"
    );
    // Markup in an excerpt is escaped, never injected.
    store_summary(
        &conn,
        id,
        1,
        "Gist.",
        "strata-test",
        r#"[{"story_id":1,"revision":1,"start":0,"end":5,"excerpt":"<script>alert(1)</script>","checked":true}]"#,
    );
    let html = gist_html(&conn, &s, false);
    assert!(html.contains("&lt;script&gt;"), "excerpt escaped: {html}");
    assert!(!html.contains("<script>"), "no raw script tag: {html}");
    // An old or corrupt citations row degrades to no line, no panic.
    store_summary(&conn, id, 1, "Gist.", "strata-test", "not json");
    let html = gist_html(&conn, &s, false);
    assert!(
        !html.contains("checked-line"),
        "corrupt citations degrade quietly: {html}"
    );
    assert!(
        html.contains("Gist."),
        "the gist body still renders: {html}"
    );
    // The comparison panel gets the same quiet treatment.
    conn.execute(
        "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/f3b','F3','Beta','Different wording of the same event, long enough to ground a passage against.','world',1,5,1)",
        [],
    )
    .unwrap();
    let b = get_story(&conn, conn.last_insert_rowid()).unwrap();
    store_comparison(
        &conn,
        id,
        1,
        "Alpha: one framing. Beta: another.",
        "extractive",
        r#"[{"story_id":1,"revision":1,"start":0,"end":2,"excerpt":"F3","checked":true}]"#,
    );
    let html = comparison_html(&conn, &s, &[s.clone(), b.clone()]);
    assert!(
        html.contains("Checked against the sources' stored text."),
        "comparison quiet line: {html}"
    );
    assert!(
        !html.contains("Passages it rests on"),
        "comparison aggregate removed: {html}"
    );
    // A comparison without citations gets no line.
    store_comparison(&conn, id, 1, "Alpha: one framing.", "extractive", "[]");
    let html = comparison_html(&conn, &s, &[s.clone(), b.clone()]);
    assert!(
        !html.contains("checked-line"),
        "no line without citations: {html}"
    );
}

#[test]
fn f10_comparison_hides_when_cited_member_revises() {
    // F10: a comparison is grounded only while its cited evidence still
    // verifies. A cited member that revises (or whose body is overwritten
    // at the same revision) makes the stored comparison stale: it must
    // not render, and the sweep must drop it so it re-qualifies.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let body_a = "The bridge opened after a long debate over the crossing. Engineers say the new span will cut travel times in half for the whole region. The debate covered cost and safety for many months.";
    let body_b = "The bridge finally opened, ending a debate that lasted many months. Local officials framed the crossing as a fresh start for the region. Critics noted that the cost grew during the debate.";
    conn.execute(
        "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/a','Bridge opens after long crossing debate','Alpha',?1,'world',1,10,1)",
        params![body_a],
    )
    .unwrap();
    let a = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES('https://ex.com/b','Bridge opens after long crossing debate ends','Beta',?1,'world',1,9,1)",
        params![body_b],
    )
    .unwrap();
    let b = conn.last_insert_rowid();
    // Raw-SQL seeds bypass insert_story's token maintenance; backfill
    // the index the way migrate() does for pre-index stories.
    backfill_story_tokens(&conn).unwrap();
    let sa = get_story(&conn, a).unwrap();
    let (body, model, cites, _sent) = generate_comparison(&conn, &sa).unwrap();
    write_comparison(&conn, a, 1, &body, &model, &cites, "[]").unwrap();
    let fresh = comparison_for(&conn, a, 1).expect("fresh comparison renders");
    assert!(
        !comparison_stale(&conn, &fresh["citations"]),
        "fresh is grounded"
    );
    // A cited member revises (correction): stale, hidden, sweep drops it.
    conn.execute(
        "UPDATE stories SET revision=2, corrected=1 WHERE id=?1",
        [b],
    )
    .unwrap();
    let raw: String = conn
        .query_row(
            "SELECT citations FROM story_comparisons WHERE story_id=?1",
            [a],
            |r| r.get(0),
        )
        .unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert!(comparison_stale(&conn, &v), "revision bump makes it stale");
    assert!(
        comparison_for(&conn, a, 1).is_none(),
        "stale comparison never renders"
    );
    assert_eq!(
        sweep_stale_comparisons(&conn),
        1,
        "sweep drops the stale row"
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM story_comparisons", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    // Body overwritten at the same revision also breaks the offsets.
    write_comparison(&conn, a, 1, &body, &model, &cites, "[]").unwrap();
    conn.execute(
        "UPDATE stories SET body=?1 WHERE id=?2",
        params![format!("PREFIX {body_b}"), b],
    )
    .unwrap();
    let raw: String = conn
        .query_row(
            "SELECT citations FROM story_comparisons WHERE story_id=?1",
            [a],
            |r| r.get(0),
        )
        .unwrap();
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert!(
        comparison_stale(&conn, &v),
        "overwritten body at same revision is stale"
    );
    assert!(comparison_for(&conn, a, 1).is_none());
}

#[test]
fn fail_job_records_the_reason_and_migrate_adds_the_column() {
    // Failed jobs used to be countable but not diagnosable; every fail_job
    // writes its reason, and old databases gain the column via migrate.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO jobs(id,kind,status,lease_owner,lease_until,attempts,created)
         VALUES(1,'summary','leased','w',999,1,1)",
        [],
    )
    .unwrap();
    assert!(fail_job(
        &conn,
        1,
        "w",
        10,
        MAX_JOB_ATTEMPTS,
        "no grounded summary"
    ));
    let (status, err): (String, String) = conn
        .query_row("SELECT status, last_error FROM jobs WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(status, "queued", "a retryable failure re-queues");
    assert_eq!(err, "no grounded summary", "the reason is stored");
    conn.execute(
        "UPDATE jobs SET attempts=?1, status='leased', lease_owner='w', lease_until=999 WHERE id=1",
        [MAX_JOB_ATTEMPTS],
    )
    .unwrap();
    assert!(fail_job(
        &conn,
        1,
        "w",
        11,
        MAX_JOB_ATTEMPTS,
        "no grounded summary"
    ));
    let status: String = conn
        .query_row("SELECT status FROM jobs WHERE id=1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "failed", "exhausted attempts fail the job");
    // An old jobs table without the column gains it.
    let old = Connection::open_in_memory().unwrap();
    old.execute_batch(
        "CREATE TABLE jobs(id INTEGER PRIMARY KEY, kind TEXT, status TEXT, attempts INTEGER DEFAULT 0);",
    )
    .unwrap();
    rainbow_store::add_jobs_last_error_column(&old).unwrap();
    rainbow_store::add_jobs_retry_after_column(&old).unwrap();
    let cols: Vec<String> = old
        .prepare("PRAGMA table_info(jobs)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert!(
        cols.contains(&"last_error".to_string()),
        "migration adds last_error"
    );
    assert!(
        cols.contains(&"retry_after".to_string()),
        "migration adds retry_after"
    );
    // Both migrations are idempotent on a table that already has them.
    rainbow_store::add_jobs_last_error_column(&old).unwrap();
    rainbow_store::add_jobs_retry_after_column(&old).unwrap();
}

#[test]
fn fail_job_backs_off_and_claim_respects_retry_after() {
    // A transient fault (model eviction) used to burn all attempts within
    // seconds; the retry now waits a backing-off window so a later attempt
    // can land once the model is back.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO jobs(id,kind,status,lease_owner,lease_until,attempts,created)
         VALUES(1,'cluster','leased','w',999,1,1000)",
        [],
    )
    .unwrap();
    // First failure (attempts=1): re-queued, retry no sooner than +60 s.
    assert!(fail_job(&conn, 1, "w", 1010, MAX_JOB_ATTEMPTS, "evicted"));
    let (status, retry_after): (String, i64) = conn
        .query_row("SELECT status, retry_after FROM jobs WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(status, "queued");
    assert_eq!(retry_after, 1010 + JOB_RETRY_BACKOFF_SECS);
    // The worker cannot claim it until the window passes.
    assert!(claim_job(&conn, "w2", 1010 + JOB_RETRY_BACKOFF_SECS - 1).is_none());
    // Once the window passes it is claimable again (attempts -> 2).
    assert_eq!(
        claim_job(&conn, "w2", 1010 + JOB_RETRY_BACKOFF_SECS),
        Some(1)
    );
    // Second failure (attempts=2): backoff doubles to 120 s.
    conn.execute(
        "UPDATE jobs SET lease_owner='w2', lease_until=9999 WHERE id=1",
        [],
    )
    .unwrap();
    let t2 = 1010 + JOB_RETRY_BACKOFF_SECS;
    assert!(fail_job(&conn, 1, "w2", t2, MAX_JOB_ATTEMPTS, "evicted"));
    let retry_after: i64 = conn
        .query_row("SELECT retry_after FROM jobs WHERE id=1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(retry_after, t2 + JOB_RETRY_BACKOFF_SECS * 2);
    // Claim the third attempt once its (doubled) window passes, then failing
    // exhausts the attempts: failed, no further retry.
    let t3 = t2 + JOB_RETRY_BACKOFF_SECS * 2;
    assert_eq!(claim_job(&conn, "w3", t3), Some(1));
    assert!(fail_job(
        &conn,
        1,
        "w3",
        t3 + 1,
        MAX_JOB_ATTEMPTS,
        "evicted"
    ));
    let (status, attempts): (String, i64) = conn
        .query_row("SELECT status, attempts FROM jobs WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(status, "failed");
    assert_eq!(attempts, 3);
}

#[test]
fn g28_scheduler_pass_wires_jobs_retention_and_telemetry() {
    // The tick wiring is the live system's heart: one pass must run due
    // jobs, then upkeep, retention and derived bounding, then top the
    // queues back up and report honest telemetry. Hermetic: in-memory DB,
    // no config file (defaults: 30-day retention, article drain off), no
    // model (extractive gists), and last_report pinned so no private
    // report touches the disk.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_767_000_000;
    set_maintenance_value(&conn, "last_report", &now.to_string());
    // The title terms must appear in the body or the extractive gist
    // (correctly) refuses to invent one, so every story shares them.
    let body = "A ceasefire was agreed in the border town after long talks, and the ceasefire holds so far. ".repeat(2);
    let seed = |url: &str, published: i64, sig: i64| {
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance,independent) VALUES(?1,'Ceasefire holds in the border town','Test Wire',?2,'world',?3,?4,1)",
            params![url, body, published, sig],
        )
        .unwrap();
    };
    seed("https://old.example/a", now - 40 * 86_400, 5);
    seed("https://fresh.example/a", now, 8);
    seed("https://fresh.example/b", now - 86_400, 6);
    seed("https://fresh.example/c", now - 2 * 86_400, 4);
    let id_of = |url: &str| -> i64 {
        conn.query_row("SELECT id FROM stories WHERE url=?1", [url], |r| r.get(0))
            .unwrap()
    };
    // Queue gist jobs for A and B up front; C must be picked up by the
    // pass's own queue top-up.
    enqueue_job(
        &conn,
        "summary",
        &id_of("https://fresh.example/a").to_string(),
    );
    enqueue_job(
        &conn,
        "summary",
        &id_of("https://fresh.example/b").to_string(),
    );
    let line = scheduler_pass(&conn, now);
    // The two queued jobs ran and wrote extractive gists.
    let a = id_of("https://fresh.example/a");
    let b = id_of("https://fresh.example/b");
    assert!(
        summary_for(&conn, a, 1).is_some(),
        "gist written for A: {line}"
    );
    assert!(
        summary_for(&conn, b, 1).is_some(),
        "gist written for B: {line}"
    );
    let done: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE kind='summary' AND status='done'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(done, 2, "both jobs committed: {line}");
    // Retention pruned the 40-day-old story (default window is 30 days).
    let old_gone: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories WHERE url='https://old.example/a'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old_gone, 0, "old story pruned: {line}");
    // The pass queued a gist job for C, which had none.
    let c = id_of("https://fresh.example/c");
    let c_queued: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE kind='summary' AND status='queued' AND payload=?1",
            [c.to_string()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(c_queued, 1, "C queued by the pass: {line}");
    // Telemetry is honest about what happened.
    assert!(line.contains("jobs=2"), "{line}");
    assert!(line.contains("auto_pruned=1"), "{line}");
    assert!(line.contains("gist_jobs=1"), "{line}");
}

/// T48/F4: fetched article text is searchable. A story with a thin feed
/// body and a long stored article must be findable through the article
/// index, and Ask must quote an article-only passage with a checked
/// citation (the story page already displays that text).
#[test]
fn search_and_ask_find_article_only_terms() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let s = Story {
        id: 0,
        url: "https://ex.com/thin".into(),
        title: "Local council meets".into(),
        summary: String::new(),
        body: "The council met on Tuesday and adjourned.".into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 5,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &s).unwrap();
    let id: i64 = conn
        .query_row("SELECT id FROM stories", [], |r| r.get(0))
        .unwrap();
    // A long fetched article whose only distinctive term never appears in
    // the feed body or title.
    let article = "The annex describes the zelphandra protocol in full. The council endorsed it unanimously after a long review of the evidence and the public comments collected during the consultation period that ran through the summer and into the autumn.".to_string()
        + &" Background notes elaborate on the same review and the consultation.".repeat(60);
    write_article_success(&conn, id, "https://ex.com/thin", &article).unwrap();
    // Feed-text search misses the article-only term; the article index finds it.
    assert_eq!(search_fts(&conn, "zelphandra", 20), Vec::<i64>::new());
    assert_eq!(search_article_fts(&conn, "zelphandra", 20), vec![id]);
    // Ask quotes the article-only passage with a checked, verbatim citation.
    let ans = ask(&conn, "what does the zelphandra protocol say");
    let cites = ans
        .get("citations")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(cites.len(), 1, "one citation: {ans}");
    assert_eq!(cites[0].get("story_id").and_then(Value::as_i64), Some(id));
    assert_eq!(cites[0].get("checked").and_then(Value::as_bool), Some(true));
    let excerpt = cites[0]
        .get("excerpt")
        .and_then(Value::as_str)
        .unwrap_or("");
    assert_ne!(excerpt, "", "the citation quotes a passage");
    assert!(
        article.contains(excerpt),
        "the excerpt is verbatim article text"
    );
}

/// T49/F5: figures enrichment is revision-pinned and the read path is
/// model-free. `figures_for_story` only looks up the current-revision
/// `story_figures` row (or falls back to the pure extractive pass); it
/// never claims budget. A correction bumps the revision, the stale row
/// stops applying, and retention cascades the row away with the story.
#[test]
fn figures_job_is_revision_pinned_and_read_path_is_model_free() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let body =
        "Sales rose $1.2 million last year. The council approved the measure 7-2 on Tuesday.";
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected) VALUES('https://ex.com/fig1','Figures pinned','s',?1,'Src','world','en',1,40,1,1,0)",
        [body],
    )
    .unwrap();
    let s = get_story(&conn, conn.last_insert_rowid()).unwrap();
    // No stored row yet: the read path answers extractively and claims no
    // budget (the old read path claimed one unit per figures request).
    let figs = figures_for_story(&conn, &s);
    assert!(
        !figs.is_empty(),
        "extractive fallback still produces figures"
    );
    assert!(figs.iter().all(|f| s.body.contains(&f.sentence)));
    assert_eq!(task_budget_used(&conn, "figures", now()), 0);
    // The worker's result, pinned at revision 1, is served as-is.
    let stored = vec![Figure {
        value: "1.2".into(),
        unit: "million".into(),
        sentence: "Sales rose $1.2 million last year.".into(),
    }];
    write_figures(
        &conn,
        s.id,
        1,
        &figures_to_json(&stored),
        "[]",
        "test-model",
    )
    .unwrap();
    assert_eq!(figures_for_story(&conn, &s), stored);
    assert_eq!(task_budget_used(&conn, "figures", now()), 0);
    // A correction bumps the revision: the stale row no longer applies and
    // the read path falls back to extractive, still claiming nothing.
    conn.execute("UPDATE stories SET revision=2 WHERE id=?1", [s.id])
        .unwrap();
    let s2 = get_story(&conn, s.id).unwrap();
    let figs2 = figures_for_story(&conn, &s2);
    assert_ne!(figs2, stored, "the stale-revision row is not served");
    assert!(figs2.iter().all(|f| s2.body.contains(&f.sentence)));
    assert_eq!(task_budget_used(&conn, "figures", now()), 0);
    // The worker re-pins at the new revision; the read path follows.
    write_figures(
        &conn,
        s.id,
        2,
        &figures_to_json(&stored),
        "[]",
        "test-model",
    )
    .unwrap();
    assert_eq!(figures_for_story(&conn, &s2), stored);
    // Retention cascades the cache with the story (S01).
    try_prune_old_at(&conn, 30, now()).unwrap();
    let left: i64 = conn
        .query_row("SELECT COUNT(*) FROM story_figures", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0, "prune removed the story_figures row");
}

/// T49/F5: the `figures` job kind is claimable and fails honestly when its
/// story is gone or no model figures can be produced; with no local figures
/// provider configured (the test environment), `enqueue_figures_jobs`
/// queues nothing rather than cycling doomed jobs.
#[test]
fn figures_job_fails_cleanly_and_enqueues_without_provider() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // No provider in the test config: nothing is enqueued.
    assert_eq!(enqueue_figures_jobs(&conn, 5), 0);
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM jobs", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    // A job for a vanished story fails honestly: it cycles through the
    // attempt bound with backoff and ends failed, never hanging or leaking
    // a lease.
    enqueue_job(&conn, "figures", "999");
    let id = conn.last_insert_rowid();
    for step in 0..3 {
        assert!(
            run_one_job(&conn, "tester", now() + step * 400).is_some(),
            "attempt {} claims the job",
            step + 1
        );
    }
    let (status, attempts): (String, i64) = conn
        .query_row("SELECT status,attempts FROM jobs WHERE id=?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(status, "failed");
    assert_eq!(attempts, 3);
}

/// T49/F5: health warns when the figures budget is exhausted, like every
/// other model task.
#[test]
fn health_budget_issues_includes_figures() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let entries = vec![
        ("agent.figures.strategy".to_string(), "model".to_string()),
        ("model.figures.daily_limit".to_string(), "1".to_string()),
    ];
    // Empty budget: no warning.
    assert!(
        !crate::health::health_budget_issues(&conn, now(), &entries)
            .iter()
            .any(|i| i.message.contains("figures"))
    );
    // Exhaust today's figures budget: the warning names the task.
    claim_budget(&conn, "figures", 1, now()).unwrap();
    let issues = crate::health::health_budget_issues(&conn, now(), &entries);
    let msgs: Vec<&str> = issues.iter().map(|i| i.message.as_str()).collect();
    assert!(
        issues
            .iter()
            .any(|i| i.severity == "warn" && i.area == "budget" && i.message.contains("figures")),
        "figures budget exhaustion warns: {msgs:?}"
    );
}

/// T61/F30: cluster has no extractive fallback, so its exhaustion message
/// must not claim one; it names the real behaviour (candidate pairs are
/// skipped or fail until the UTC day boundary).
#[test]
fn health_budget_cluster_message_is_honest() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let entries = vec![
        ("agent.cluster.strategy".to_string(), "model".to_string()),
        ("model.cluster.daily_limit".to_string(), "1".to_string()),
    ];
    // Empty budget: no warning.
    assert!(
        !crate::health::health_budget_issues(&conn, now(), &entries)
            .iter()
            .any(|i| i.message.contains("cluster"))
    );
    // Exhaust today's cluster budget: the warning is honest about the
    // fallback that does not exist.
    claim_budget(&conn, "cluster", 1, now()).unwrap();
    let issues = crate::health::health_budget_issues(&conn, now(), &entries);
    let cluster = issues
        .iter()
        .find(|i| i.area == "budget" && i.message.contains("cluster"))
        .expect("cluster budget exhaustion warns");
    assert!(
        cluster
            .message
            .contains("candidate pairs are skipped or fail until the UTC day boundary"),
        "honest cluster message: {}",
        cluster.message
    );
    assert!(
        !cluster.message.contains("extractive fallback"),
        "cluster must not claim a fallback that does not exist: {}",
        cluster.message
    );
}

/// T84: chart spec rows are accepted only when fully grounded. The model
/// may propose anything; only rows whose sentence appears verbatim in the
/// body and whose label/value/unit appear inside that sentence survive.
/// Malformed JSON falls back to the extractive result (an empty spec), so
/// no ungrounded number can ever reach a chart.
#[test]
fn figure_spec_rejects_ungrounded_rows() {
    let body = "Harvest yields rose 12 percent to 4.5 million tons, the ministry \
                said. The festival began on March 3 in the valley.";
    // Two grounded rows: a bars row and a timeline row with an empty unit.
    let good = concat!(
        "Sure, here you go: [{\"type\": \"bars\", \"label\": \"Harvest yields\", ",
        "\"value\": \"12\", \"unit\": \"percent\", \"sentence\": \"Harvest yields rose 12 percent to 4.5 million tons, the ministry said.\"}, ",
        "{\"type\": \"timeline\", \"label\": \"festival\", \"value\": \"March 3\", \"unit\": \"\", ",
        "\"sentence\": \"The festival began on March 3 in the valley.\"}]",
    );
    let rows = extract_figure_spec(good, body);
    assert_eq!(rows.len(), 2, "both grounded rows survive: {rows:?}");
    assert_eq!(rows[0].kind, "bars");
    assert_eq!(rows[0].value, "12");
    assert_eq!(rows[1].kind, "timeline");
    assert_eq!(rows[1].unit, "");
    // A numeric value is stringified and must still appear in the sentence.
    let numeric = r#"[{"type": "bars", "label": "Harvest yields", "value": 12, "unit": "percent", "sentence": "Harvest yields rose 12 percent to 4.5 million tons, the ministry said."}]"#;
    let rows = extract_figure_spec(numeric, body);
    assert_eq!(
        rows.len(),
        1,
        "a numeric value is kept when grounded: {rows:?}"
    );
    assert_eq!(rows[0].value, "12");
    // Each grounding failure rejects the row on its own.
    let rejected = [
        // Sentence not in the body at all.
        r#"[{"type": "bars", "label": "Harvest yields", "value": "12", "unit": "percent", "sentence": "Stocks rose 9 percent."}]"#,
        // Label not in the sentence.
        r#"[{"type": "bars", "label": "Unemployment", "value": "12", "unit": "percent", "sentence": "Harvest yields rose 12 percent to 4.5 million tons, the ministry said."}]"#,
        // Value not in the sentence (an invented number).
        r#"[{"type": "bars", "label": "Harvest yields", "value": "99", "unit": "percent", "sentence": "Harvest yields rose 12 percent to 4.5 million tons, the ministry said."}]"#,
        // Unit not in the sentence.
        r#"[{"type": "bars", "label": "Harvest yields", "value": "12", "unit": "bushels", "sentence": "Harvest yields rose 12 percent to 4.5 million tons, the ministry said."}]"#,
        // Unknown chart type.
        r#"[{"type": "pie", "label": "Harvest yields", "value": "12", "unit": "percent", "sentence": "Harvest yields rose 12 percent to 4.5 million tons, the ministry said."}]"#,
        // Empty label.
        r#"[{"type": "bars", "label": "", "value": "12", "unit": "percent", "sentence": "Harvest yields rose 12 percent to 4.5 million tons, the ministry said."}]"#,
    ];
    for reply in rejected {
        assert!(
            extract_figure_spec(reply, body).is_empty(),
            "ungrounded row rejected: {reply}"
        );
    }
    // Malformed JSON (or no JSON) yields nothing: the caller keeps the
    // extractive figures instead.
    for reply in ["not json at all", "", "[{broken", "{\"type\": \"bars\"}"] {
        assert!(
            extract_figure_spec(reply, body).is_empty(),
            "malformed reply yields an empty spec: {reply:?}"
        );
    }
}

/// T84: the `spec` column migration is idempotent and gives old databases
/// the column with the `'[]'` default; running it again is a no-op.
#[test]
fn t84_figures_spec_column_migration() {
    let conn = Connection::open_in_memory().unwrap();
    // A database from before the spec column existed.
    conn.execute_batch(
        "CREATE TABLE story_figures(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, figures TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL);",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO story_figures(story_id,revision,figures,model,created) VALUES(1,1,'[]','old',0)",
        [],
    )
    .unwrap();
    add_story_figures_spec_column(&conn).unwrap();
    add_story_figures_spec_column(&conn).unwrap(); // idempotent
    let spec: String = conn
        .query_row("SELECT spec FROM story_figures WHERE story_id=1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(spec, "[]", "the old row gets the default spec");
    // A fresh database from the schema also has the column.
    let conn2 = Connection::open_in_memory().unwrap();
    conn2.execute_batch(SCHEMA).unwrap();
    let cols: Vec<String> = conn2
        .prepare("PRAGMA table_info(story_figures)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert!(cols.iter().any(|c| c == "spec"), "fresh schema has spec");
}

// Owner 2027-01-01: visual-feed lead-image drain (fetch.images).

#[test]
fn enqueue_thumb_jobs_bounds_and_dedupes() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    // Two visible stories without assets.
    for i in 0..2 {
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance) VALUES(?1,?2,'TestWire','body text here','world',?3,50)",
            rusqlite::params![format!("https://ex.com/{i}"), format!("Story {i}"), now - i * 60],
        )
        .unwrap();
    }
    let n = enqueue_thumb_jobs(&conn, 5, 2000);
    assert_eq!(n, 2, "both visible stories queued");
    let queued: i64 = conn
        .query_row("SELECT COUNT(*) FROM jobs WHERE kind='thumb'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(queued, 2);
    // A second pass does not double-queue (active job today).
    let n2 = enqueue_thumb_jobs(&conn, 5, 2000);
    assert_eq!(n2, 0, "deduped by the active job");
    // cap=0 disables; max_stored bounds the total.
    assert_eq!(enqueue_thumb_jobs(&conn, 0, 2000), 0);
    conn.execute(
        "INSERT INTO assets(story_id,kind,path,width,height,credit,alt,origin_url,licensed,created) VALUES(1,'still','x.jpg',800,450,'','','',1,?1)",
        [now],
    )
    .unwrap();
    assert_eq!(enqueue_thumb_jobs(&conn, 5, 1), 0, "max_stored reached");
    // Free story 2's job (done, not active) so the pass can reach it again:
    // story 1 is excluded by its asset, story 2 queues.
    conn.execute(
        "UPDATE jobs SET status='done' WHERE kind='thumb' AND payload='2'",
        [],
    )
    .unwrap();
    assert_eq!(
        enqueue_thumb_jobs(&conn, 5, 2000),
        1,
        "asset-having story excluded, the other queues"
    );
}

#[test]
fn enqueue_thumb_jobs_excludes_blocked_candidates_before_limit() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    // Three stories; the top two by significance have failed thumb jobs
    // created today. Owner 2027-01-01: the exclusion must happen before
    // the LIMIT, or a blocked top window starves every eligible story
    // behind it (the live feed stopped getting images exactly this way).
    for i in 0..3 {
        conn.execute(
            "INSERT INTO stories(url,title,source,body,topic,published,significance) VALUES(?1,?2,'TestWire','body text here','world',?3,?4)",
            rusqlite::params![
                format!("https://ex.com/{i}"),
                format!("Story {i}"),
                now - i * 60,
                90 - i * 10
            ],
        )
        .unwrap();
    }
    let real_now: i64 = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap();
    for payload in ["1", "2"] {
        conn.execute(
            "INSERT INTO jobs(kind,payload,status,created) VALUES('thumb',?1,'failed',?2)",
            rusqlite::params![payload, real_now],
        )
        .unwrap();
    }
    let n = enqueue_thumb_jobs(&conn, 5, 2000);
    assert_eq!(n, 1, "the blocked top window does not starve story 3");
    let payload: String = conn
        .query_row(
            "SELECT payload FROM jobs WHERE kind='thumb' AND status='queued'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(payload, "3");
}

#[test]
fn images_config_defaults_and_clamps() {
    // Keys must be known, or parse_config would drop them and the drain
    // would never see the owner's settings.
    let (entries, unknown) = parse_config(
        "[fetch.images]\nenabled = \"true\"\nbacklog_per_tick = \"7\"\nmax_stored = \"500\"\n",
    );
    assert!(unknown.is_empty(), "keys must be known: {unknown:?}");
    assert_eq!(images_config(&entries), (true, 7, 500));
    // Absent: off, default drain 5, default bound 2000.
    assert_eq!(images_config(&[]), (false, 5, 2000));
    // Drain clamps to 0..20; bound clamps to 0..100_000.
    let (over, _) = parse_config(
        "[fetch.images]\nenabled = \"yes\"\nbacklog_per_tick = \"99\"\nmax_stored = \"999999\"\n",
    );
    assert_eq!(images_config(&over), (true, 20, 100_000));
    let (off, _) = parse_config(
        "[fetch.images]\nenabled = \"false\"\nbacklog_per_tick = \"0\"\nmax_stored = \"0\"\n",
    );
    assert_eq!(images_config(&off), (false, 0, 0));
}
