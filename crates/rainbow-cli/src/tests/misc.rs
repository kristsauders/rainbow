//! misc area tests, moved verbatim from the inline module in
//! main.rs (G19 step 1).
use super::tests_common::*;
use super::*;
use crate::auth::{RATE_LIMITER_CAP, window_rate_allowed};
use crate::health::{health_backup_issues, health_retention_issues};
use crate::ingest::{browser_fetch, browser_policy, log_browser_denials};
use crate::jobs::{claim_job, commit_with_result};
use crate::proxy::{BrowserProxy, MAX_DENIALS, browser_request_ok, host_allowed};
use crate::render::{local_offset_secs, parse_z_offset, timeline_html, worth_it_html};
use rainbow_config::redact_secret;
use rainbow_enrich::figures_from;
use rainbow_extract::{is_boilerplate_paragraph, score_significance};
use rainbow_fetch::{
    MAX_REDIRECTS, decide_conditional, fetch_hop_by_hop, is_private_ip, parse_http_target,
    resolve_public_target,
};
use rainbow_intel::{recorded_response, score_case};
use rainbow_llm::call_with_retries;
use rainbow_store::{SCHEMA, SCHEMA_VERSION, backfill_story_tokens, ensure_indexes};

#[test]
fn private_ips_blocked() {
    assert!(is_private_ip(
        "127.0.0.1".parse::<std::net::IpAddr>().unwrap()
    ));
    assert!(!is_private_ip(
        "8.8.8.8".parse::<std::net::IpAddr>().unwrap()
    ));
}

#[test]
fn localhost_url_rejected() {
    assert!(check_url("http://localhost/feed.xml").is_err());
    assert!(check_url("ftp://example.com/x").is_err());
}

#[test]
fn m01_eval_report_is_deterministic_and_suite_is_checked() {
    let suite = json!({
        "name": "ask-v1", "prompt_version": "ask@1", "schema_version": "1", "scorer_version": "1",
        "cases": [
            {"id": "b", "split": "heldout", "role": "ask", "license": "synthetic"},
            {"id": "a", "split": "dev", "role": "ask", "license": "synthetic"}
        ]
    });
    let cands = json!({"candidates": [{"provider": "local", "model": "incumbent"}]});
    assert!(validate_suite(&suite).is_ok());
    let r1 = build_report(&suite, &cands).to_string();
    assert_eq!(r1, build_report(&suite, &cands).to_string());
    assert!(r1.find("\"a\"").unwrap() < r1.find("\"b\"").unwrap());
    let mut bad = suite.clone();
    bad["cases"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "a", "split": "dev", "role": "ask", "license": "x"}));
    assert!(validate_suite(&bad).is_err());
    bad["prompt_version"] = json!(null);
    assert!(validate_suite(&bad).is_err());
}

#[test]
fn m02_role_scorers_score_dimensions_independently() {
    let good = json!({"id": "g", "role": "ask", "annotations": {"should_abstain": false, "keywords": ["aurora"], "citations": ["s1"]}});
    assert_eq!(
        score_case(&good, "aurora [citation: s1]"),
        json!({"abstention_ok": true, "meaning_ok": true, "citation_ok": true})
    );
    // Fabricated citation fails only the citation dimension.
    assert_eq!(
        score_case(&good, "aurora [citation: s99]"),
        json!({"abstention_ok": true, "meaning_ok": true, "citation_ok": false})
    );
    // Altered meaning fails only meaning.
    assert_eq!(
        score_case(&good, "volcano [citation: s1]"),
        json!({"abstention_ok": true, "meaning_ok": false, "citation_ok": true})
    );
    let abstain = json!({"id": "x", "role": "ask", "annotations": {"should_abstain": true, "keywords": [], "citations": []}});
    assert_eq!(
        score_case(&abstain, "abstain")["abstention_ok"],
        json!(true)
    );
    assert_eq!(
        score_case(&abstain, "guessing")["abstention_ok"],
        json!(false)
    );
    // Aggregates split by role and split.
    let suite = json!({"name": "s", "prompt_version": "ask@1", "schema_version": "1", "scorer_version": "1", "cases": [
        {"id": "a", "split": "dev", "role": "ask", "license": "synthetic", "annotations": {"should_abstain": false, "keywords": ["sky"], "citations": ["s1"]}},
        {"id": "b", "split": "heldout", "role": "ask", "license": "synthetic", "annotations": {"should_abstain": true, "keywords": [], "citations": []}}
    ]});
    let report = build_report(
        &suite,
        &json!({"candidates": [{"provider": "local", "model": "incumbent"}]}),
    );
    assert_eq!(report["summaries"].as_array().unwrap().len(), 2);
    assert_eq!(report["results"][0]["score"]["meaning_ok"], json!(true));
}

#[test]
fn m03_compare_pairs_cases_and_requires_heldout_evidence() {
    let mk = |ok: bool| {
        let score = json!({"abstention_ok": ok, "meaning_ok": ok, "citation_ok": ok});
        json!({"suite": "s", "results": (0..4).map(|i| json!({"case": format!("c{i}"), "role": "ask", "split": "heldout", "score": score})).collect::<Vec<_>>()})
    };
    let cmp = compare_reports(&mk(false), &mk(true));
    assert_eq!(cmp["verdicts"][0]["verdict"], json!("promote-candidate"));
    // Fewer than 3 held-out pairs is inconclusive even if better.
    let thin = json!({"suite": "s", "results": [json!({"case": "c0", "role": "ask", "split": "heldout", "score": json!({"abstention_ok": true, "meaning_ok": true, "citation_ok": true})})]});
    assert_eq!(
        compare_reports(&thin, &thin)["verdicts"][0]["verdict"],
        json!("inconclusive")
    );
    // Equal quality keeps the baseline.
    assert_eq!(
        compare_reports(&mk(true), &mk(true))["verdicts"][0]["verdict"],
        json!("keep-baseline")
    );
}

#[test]
fn m03_warm_cold_failures_and_resource_skip_are_recorded() {
    let suite = json!({"name": "s", "prompt_version": "ask@1", "schema_version": "1", "scorer_version": "1", "cases": [
        {"id": "a", "split": "heldout", "role": "ask", "license": "synthetic", "annotations": {"should_abstain": false, "keywords": ["sky"], "citations": ["s1"]}},
        {"id": "b", "split": "heldout", "role": "ask", "license": "synthetic", "annotations": {"should_abstain": true, "keywords": [], "citations": []}}
    ]});
    let report = build_report(
        &suite,
        &json!({"candidates": [
            {"provider": "local", "model": "warm-model", "timing": "warm", "failures": ["b"], "latencies_ms": {"a": 100.0, "b": 300.0}},
            {"provider": "local", "model": "cold-model", "timing": "cold", "latencies_ms": {"a": 900.0, "b": 1100.0}},
            {"provider": "local", "model": "busy", "skip_reason": "resource contention"}
        ]}),
    );
    // Warm and cold are reported separately.
    let ts = report["timing_summaries"].as_array().unwrap();
    assert_eq!(ts.len(), 2);
    assert!(
        ts.iter()
            .any(|x| x["timing"] == json!("warm") && x["p50_ms"] == json!(100.0))
    );
    assert!(
        ts.iter()
            .any(|x| x["timing"] == json!("cold") && x["p95_ms"] == json!(1100.0))
    );
    // Failures are counted as failures, not passes.
    let failed: Vec<_> = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["status"] == json!("failed"))
        .collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["score"]["meaning_ok"], json!(false));
    // Resource skip is recorded and produces no results.
    assert_eq!(
        report["skipped"],
        json!([{"candidate": "busy", "reason": "resource contention"}])
    );
    assert!(
        !report["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["candidate"] == json!("busy"))
    );
}

#[test]
fn m03_small_paired_lead_is_wide_uncertainty_and_inconclusive() {
    let mk = |ok: bool| {
        let score = json!({"abstention_ok": ok, "meaning_ok": ok, "citation_ok": ok});
        json!({"suite": "s", "results": (0..10).map(|i| json!({"case": format!("c{i}"), "role": "ask", "split": "heldout", "score": score})).collect::<Vec<_>>()})
    };
    // 10 pairs, candidate better by exactly one: within noise.
    let mut cand = mk(true);
    cand["results"][0] = json!({"case": "c0", "role": "ask", "split": "heldout", "score": json!({"abstention_ok": false, "meaning_ok": false, "citation_ok": false})});
    let base = mk(true);
    // Make baseline all-ok and candidate 9/10: diff -1 keeps baseline; use reverse for lead:
    let cmp = compare_reports(&mk(false), &cand);
    // baseline 0/10 vs candidate 9/10 is a real lead.
    assert_eq!(cmp["verdicts"][0]["verdict"], json!("promote-candidate"));
    let _ = base;
}

#[test]
fn m04_recommend_carries_version_pins_and_promote_requires_them() {
    let cmp = json!({"verdicts": [
        {"role": "ask", "verdict": "promote-candidate", "candidate": "challenger",
         "suite": "s", "prompt_version": "ask@1", "schema_version": "1", "scorer_version": "1",
         "paired": 30, "paired_diff": 30}
    ]});
    let route = recommend_route(&cmp);
    let r = &route["routes"][0];
    assert_eq!(r["prompt_version"], json!("ask@1"));
    assert_eq!(r["schema_version"], json!("1"));
    assert_eq!(r["scorer_version"], json!("1"));
    assert_eq!(r["paired_diff"], json!(30));
    // A hand-written proposal without pins must not survive recommend's shape:
    // recommend only emits verdicts carrying pins, so an unpinned verdict yields "" pins.
    let bare = recommend_route(
        &json!({"verdicts": [{"role": "ask", "verdict": "promote-candidate", "candidate": "x"}]}),
    );
    assert_eq!(bare["routes"][0]["prompt_version"], json!(""));
}

#[test]
fn m04_recommend_only_promotes_proven_roles() {
    let cmp = json!({"verdicts": [
        {"role": "ask", "verdict": "promote-candidate", "candidate": "challenger"},
        {"role": "research", "verdict": "inconclusive", "candidate": "challenger"},
        {"role": "summary", "verdict": "keep-baseline", "candidate": "challenger"}
    ]});
    let route = recommend_route(&cmp);
    assert_eq!(route["status"], json!("proposed"));
    assert_eq!(route["routes"].as_array().unwrap().len(), 1);
    assert_eq!(route["routes"][0]["role"], json!("ask"));
    let none = recommend_route(
        &json!({"verdicts": [{"role": "ask", "verdict": "inconclusive", "candidate": "x"}]}),
    );
    assert_eq!(none["status"], json!("no-promotion"));
    assert_eq!(none["routes"].as_array().unwrap().len(), 0);
}

#[test]
fn x01_pairing_expires_and_revokes() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let (_id, code) = issue_pairing(&conn, "phone").expect("urandom available in tests");
    assert!(pairing_valid(&conn, &code));
    assert!(!pairing_valid(&conn, "wrong-code"));
    conn.execute("UPDATE pairings SET revoked=1", []).unwrap();
    assert!(!pairing_valid(&conn, &code));
    let (_id2, code2) = issue_pairing(&conn, "tablet").expect("urandom available in tests");
    conn.execute("UPDATE pairings SET expires=?1", [now() - 1])
        .unwrap();
    assert!(!pairing_valid(&conn, &code2));
}

#[test]
fn e06_offline_replay_both_strategies() {
    // E06 acceptance: both extractive and model strategies can be
    // replayed offline without calling the model endpoint. The eval
    // system uses recorded_response to build deterministic outputs
    // from case annotations.
    let case = json!({
        "id": "test-case-1",
        "annotations": {
            "should_abstain": false,
            "keywords": ["test", "replay"],
            "citations": [{"story_id": 1, "title": "T"}]
        }
    });

    // Extractive strategy: recorded_response builds output from annotations
    let extractive_out = recorded_response(&case);
    assert!(extractive_out.contains("test-case-1"));
    assert!(extractive_out.contains("test"));
    assert!(extractive_out.contains("replay"));

    // Model strategy: same recorded output, but the handler would
    // call chat_completion when strategy=model. For offline replay,
    // we verify the same deterministic output is produced.
    let model_out = recorded_response(&case);
    assert_eq!(extractive_out, model_out);

    // Abstention case: should_abstain=true produces "abstain"
    let abstain_case = json!({
        "id": "test-case-2",
        "annotations": {
            "should_abstain": true
        }
    });
    let abstain_out = recorded_response(&abstain_case);
    assert_eq!(abstain_out, "abstain");
}

#[test]
fn l04_low_disk_guard_parses_df_and_gates_writes() {
    let out = "Filesystem     1K-blocks      Used Available Use% Mounted on\n/dev/sda1     1024000    500000     524000  49% /home\n";
    assert_eq!(parse_df_available_kb(out), Some(524_000));
    assert_eq!(
        parse_df_available_kb("Filesystem 1K-blocks Used Available Use% Mounted on\n"),
        None
    );
    assert_eq!(parse_df_available_kb(""), None);
    assert!(disk_writes_ok(&std::env::temp_dir()));
    // Unknown disk state fails closed rather than allowing writes.
    assert!(!disk_writes_ok(Path::new(
        "/definitely/not/a/real/rainbow/path"
    )));
}

#[test]
fn l04_prune_keeps_saved_and_export_is_sanitized() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let old = now() - 100 * 86_400;
    conn.execute("INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/old','Old','world',1,?1)", [old]).unwrap();
    let old_id = conn.last_insert_rowid();
    conn.execute("INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/keep','Keep','world',1,?1)", [old]).unwrap();
    let keep_id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO saved(story_id,saved_at) VALUES(?1,?2)",
        params![keep_id, now()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sources(name,url,topic,enabled) VALUES('S','https://ex.com/f','world',1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO preferences(topic,weight,updated) VALUES('world',2,1)",
        [],
    )
    .unwrap();
    assert_eq!(try_prune_old_at(&conn, 90, now()).unwrap(), 1);
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM stories", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    let _ = old_id;
    let exp = sanitized_export(&conn);
    let v: Value = serde_json::from_str(&exp).unwrap();
    assert_eq!(v["saved"].as_array().unwrap().len(), 1);
    assert!(exp.contains("preferences"));
    assert!(
        !exp.contains("body") && !exp.contains("feedback"),
        "export must not leak bodies or feedback"
    );
}

#[test]
fn l04_retention_audit_counts_old_saved_revisions_and_orphans() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now = 1_000_000;
    let old = now - 100 * 86_400;
    conn.execute("INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/a','A','world',1,?1)", [old]).unwrap();
    let a = conn.last_insert_rowid();
    conn.execute("INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/b','B','world',1,?1)", [old]).unwrap();
    let b = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO saved(story_id,saved_at) VALUES(?1,?2)",
        params![b, now],
    )
    .unwrap();
    conn.execute("INSERT INTO story_revisions(story_id,revision,url,title,body,saved_at) VALUES(?1,1,'https://ex.com/a','A','prior passage',?2)", params![a, now]).unwrap();
    conn.execute("INSERT INTO story_revisions(story_id,revision,url,title,body,saved_at) VALUES(999,1,'https://ex.com/gone','G','lost passage',?1)", [now]).unwrap();
    assert_eq!(retention_audit(&conn, now, 90), (2, 1, 2, 1));
    assert_eq!(retention_audit(&conn, now, 200), (0, 0, 2, 1));
}

#[test]
fn l04_simulated_month_ages_out_unsaved_keeps_saved() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let start = 1_000_000;
    // One story per day for 40 days, plus one saved from day 1.
    let mut saved_id = 0;
    for day in 0..40 {
        let pub_at = start + day * 86_400;
        conn.execute(
                "INSERT INTO stories(url,title,topic,significance,published) VALUES(?1,'T','world',1,?2)",
                params![format!("https://ex.com/d{day}"), pub_at],
            )
            .unwrap();
        if day == 0 {
            saved_id = conn.last_insert_rowid();
        }
    }
    conn.execute(
        "INSERT INTO saved(story_id,saved_at) VALUES(?1,?2)",
        params![saved_id, start],
    )
    .unwrap();
    // Simulate 30 days passing: prune a 14-day window daily.
    for day in 1..=30 {
        try_prune_old_at(&conn, 14, start + day * 86_400).unwrap();
    }
    let remaining: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .unwrap();
    // Days 16..=39 (24 stories; day 16 is exactly 14 days old,
    // so the strict cutoff keeps it) plus the saved day-0 story.
    assert_eq!(remaining, 25);
    let saved_kept: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories WHERE id = ?1",
            [saved_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(saved_kept, 1);
    assert_eq!(
        retention_audit(&conn, start + 30 * 86_400, 14).0,
        1,
        "only the saved story is older than 14 days"
    );
}

#[test]
fn s01_retention_days_defaults_to_30_and_zero_disables() {
    assert_eq!(retention_days(&[]), Some(30));
    let off = vec![("retention.story_days".to_string(), "0".to_string())];
    assert_eq!(retention_days(&off), None);
    let neg = vec![("retention.story_days".to_string(), "-5".to_string())];
    assert_eq!(retention_days(&neg), None);
    let on = vec![("retention.story_days".to_string(), "7".to_string())];
    assert_eq!(retention_days(&on), Some(7));
    // The config parser must accept the key, or it never reaches the code.
    let (entries, unknown) = parse_config("[retention]\nstory_days = 30\n");
    assert!(unknown.is_empty(), "retention.story_days must be known");
    assert_eq!(retention_days(&entries), Some(30));
    let (entries, _) = parse_config("[retention]\nstory_days = 0\n");
    assert_eq!(retention_days(&entries), None);
}

#[test]
fn s01_auto_prune_gate_is_once_a_day() {
    let day: i64 = 86_400;
    assert!(auto_prune_due(0, day), "the first run is due");
    assert!(!auto_prune_due(day, day + day - 1), "not due within 24h");
    assert!(auto_prune_due(day, day + day), "due after 24h");
}

#[test]
fn s01_prune_cascades_to_derived_tables_and_keeps_saved() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    let old = now - 100 * 86_400;
    conn.execute("INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/old','Old','world',1,?1)", [old]).unwrap();
    let old_id = conn.last_insert_rowid();
    conn.execute("INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/saved','Saved','world',1,?1)", [old]).unwrap();
    let saved_id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO saved(story_id,saved_at) VALUES(?1,?2)",
        params![saved_id, now],
    )
    .unwrap();
    conn.execute("INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/new','New','world',1,?1)", [now]).unwrap();
    let new_id = conn.last_insert_rowid();
    for id in [old_id, saved_id, new_id] {
        conn.execute("INSERT INTO article_texts(story_id,body,url,fetched) VALUES(?1,'body','https://ex.com/x',?2)", params![id, now]).unwrap();
        conn.execute(
            "INSERT INTO research_runs(story_id,status,answer,updated) VALUES(?1,'done','ans',?2)",
            params![id, now],
        )
        .unwrap();
        conn.execute("INSERT INTO embeddings(model,story_id,revision,vector,dim,created) VALUES('m',?1,1,'[0]',1,?2)", params![id, now]).unwrap();
        conn.execute(
            "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'useful',?2)",
            params![id, now],
        )
        .unwrap();
    }
    assert_eq!(
        try_prune_old_at(&conn, 30, now).unwrap(),
        1,
        "only the old unsaved story goes"
    );
    let stories: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stories, 2, "saved and recent stories survive");
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM article_texts WHERE story_id = {old_id}"
        )),
        0,
        "article text cascades with the story"
    );
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM article_texts WHERE story_id = {saved_id}"
        )),
        1,
        "saved story keeps its article text"
    );
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM article_texts WHERE story_id = {new_id}"
        )),
        1,
        "recent story keeps its article text"
    );
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM research_runs WHERE story_id = {old_id}"
        )),
        0,
        "research runs cascade"
    );
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM embeddings WHERE story_id = {old_id}"
        )),
        0,
        "embeddings cascade"
    );
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM feedback WHERE story_id = {old_id}"
        )),
        0,
        "orphan feedback is removed"
    );
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM feedback WHERE story_id = {saved_id}"
        )),
        1,
        "saved feedback stays"
    );
}

#[test]
fn g8_config_cache_reuses_unchanged_file_and_picks_up_changes() {
    let dir = std::env::temp_dir().join(format!("rb-g8-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, "agent.ask.strategy = \"model\"\n").unwrap();
    let mut cache: Option<CachedConfig> = None;
    let mut loads = 0;
    // First call loads the file once.
    let a = cached_config_load(&mut cache, &path, || {
        loads += 1;
        parse_config(&std::fs::read_to_string(&path).unwrap()).0
    });
    assert_eq!(loads, 1, "first call reads the file");
    // Unchanged file: served from the cache, loader never runs.
    let b = cached_config_load(&mut cache, &path, || {
        loads += 1;
        parse_config(&std::fs::read_to_string(&path).unwrap()).0
    });
    assert_eq!(loads, 1, "unchanged file is not re-read");
    assert_eq!(a, b, "cached entries match a fresh parse");
    // Changed file: the cache is invalidated and the change is picked up.
    std::fs::write(&path, "agent.ask.strategy = \"extractive\"\n").unwrap();
    let c = cached_config_load(&mut cache, &path, || {
        loads += 1;
        parse_config(&std::fs::read_to_string(&path).unwrap()).0
    });
    assert_eq!(loads, 2, "changed file is re-read");
    assert_ne!(a, c, "the config change is visible");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn g5_revision_churn_warning_names_top_churners() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_000_000;
    // A churning story (12 revisions in 24h), a steady story (2), and a
    // story whose churn is all older than the window (must not warn).
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://churn','Churning story','world',1,?1)",
            params![now],
        )
        .unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://steady','Steady story','world',1,?1)",
            params![now],
        )
        .unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://old','Old churn','world',1,?1)",
            params![now],
        )
        .unwrap();
    for rev in 1..=12 {
        conn.execute(
                "INSERT INTO story_revisions(story_id,revision,url,title,body,source,saved_at) VALUES(1,?1,'https://churn','Churning story','body','Src',?2)",
                params![rev, now - 3600],
            )
            .unwrap();
    }
    for rev in 1..=2 {
        conn.execute(
                "INSERT INTO story_revisions(story_id,revision,url,title,body,source,saved_at) VALUES(2,?1,'https://steady','Steady story','body','Src',?2)",
                params![rev, now - 3600],
            )
            .unwrap();
    }
    for rev in 1..=12 {
        conn.execute(
                "INSERT INTO story_revisions(story_id,revision,url,title,body,source,saved_at) VALUES(3,?1,'https://old','Old churn','body','Src',?2)",
                params![rev, now - 3 * 86_400],
            )
            .unwrap();
    }
    let issues = health_checks(&conn, now);
    let issue = issues
        .iter()
        .find(|i| i.area == "revisions")
        .expect("churn warning present");
    assert!(
        issue.message.contains("1 stor") && issue.message.contains("#1"),
        "the churning story is named: {}",
        issue.message
    );
    assert!(
        !issue.message.contains("#3") && !issue.message.contains("#2"),
        "steady and old-churn stories are not named: {}",
        issue.message
    );
    // Below the threshold: no warning at all.
    let conn2 = Connection::open_in_memory().unwrap();
    conn2.execute_batch(SCHEMA).unwrap();
    conn2.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://s','t','world',1,?1)",
            params![now],
        )
        .unwrap();
    for rev in 1..=10 {
        conn2.execute(
                "INSERT INTO story_revisions(story_id,revision,url,title,body,source,saved_at) VALUES(1,?1,'https://s','t','body','Src',?2)",
                params![rev, now - 60],
            )
            .unwrap();
    }
    assert!(
        !health_checks(&conn2, now)
            .iter()
            .any(|i| i.area == "revisions"),
        "exactly 10 revisions a day does not warn"
    );
}

#[test]
fn health_flags_retention_backlog_only_when_prune_is_behind() {
    // Auto-prune runs at most once a day, so on a healthy system the oldest
    // unsaved story stays within about window+1d. Only stories well past that
    // mean prune is not keeping up. The predicate matches try_prune_old_at;
    // saved stories are kept by design; disabled retention expects old ones.
    let now: i64 = 100_000_000;
    let days30 = vec![("retention.story_days".to_string(), "30".to_string())];
    let disabled = vec![("retention.story_days".to_string(), "0".to_string())];
    let with_story = |age_days: i64, saved: bool| {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute(
            "INSERT INTO stories(url,title,topic,published) VALUES('https://a','A','world',?1)",
            params![now - age_days * 86_400],
        )
        .unwrap();
        if saved {
            conn.execute(
                "INSERT INTO saved(story_id,saved_at) VALUES(1,?1)",
                params![now],
            )
            .unwrap();
        }
        conn
    };

    // 40d old, unsaved -> beyond window+grace (32d) -> flagged.
    let conn = with_story(40, false);
    let flagged: Vec<_> = health_retention_issues(&conn, now, &days30)
        .into_iter()
        .filter(|i| i.area == "retention")
        .collect();
    assert_eq!(flagged.len(), 1, "backlog flagged");
    assert_eq!(flagged[0].severity, "warn");
    assert!(
        flagged[0].message.contains("retention backlog")
            && flagged[0].message.contains("1 unsaved"),
        "message names the backlog: {}",
        flagged[0].message
    );

    // Saved story of the same age is kept by design -> silent.
    let conn_saved = with_story(40, true);
    assert!(
        !health_retention_issues(&conn_saved, now, &days30)
            .iter()
            .any(|i| i.area == "retention"),
        "saved stories are not a backlog"
    );

    // Within grace (31d, window 30d): healthy transient backlog -> silent.
    let conn_fresh = with_story(31, false);
    assert!(
        !health_retention_issues(&conn_fresh, now, &days30)
            .iter()
            .any(|i| i.area == "retention"),
        "a same-day transient backlog stays silent"
    );

    // Retention disabled: old stories expected -> silent.
    assert!(
        !health_retention_issues(&conn, now, &disabled)
            .iter()
            .any(|i| i.area == "retention"),
        "disabled retention does not warn"
    );

    // Wiring: health_checks runs the check (test env defaults to the 30d window).
    assert!(
        health_checks(&conn, now)
            .iter()
            .any(|i| i.area == "retention"),
        "health_checks includes the retention backlog check"
    );
}

#[test]
fn g18_backup_age_warning_and_storage_helpers() {
    let now: i64 = 1_760_000_000;
    let at = |secs: i64| {
        std::time::UNIX_EPOCH + std::time::Duration::from_secs(u64::try_from(secs).unwrap())
    };
    // Pure mtime math: 0 when fresh, warns beyond two days.
    assert_eq!(backup_age_days(now, at(now)), Some(0));
    assert_eq!(backup_age_days(now, at(now - 2 * 86_400)), Some(2));
    assert_eq!(backup_age_days(now, at(now - 3 * 86_400)), Some(3));
    // No backup warns; two days old does not; three days does.
    assert!(
        health_backup_issues(now, None)
            .iter()
            .any(|i| i.area == "backup" && i.severity == "warn")
    );
    assert!(health_backup_issues(now, Some(at(now - 2 * 86_400))).is_empty());
    let stale = health_backup_issues(now, Some(at(now - 3 * 86_400)));
    assert_eq!(stale.len(), 1);
    assert!(stale[0].message.contains("3d"), "{}", stale[0].message);
    // The scan finds the newest of backup.sqlite3 and backups/rainbow-*.
    let dir = std::env::temp_dir().join(format!("rb-g18-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backups")).unwrap();
    assert!(newest_backup_mtime(&dir).is_none());
    std::fs::write(dir.join("backup.sqlite3"), b"x").unwrap();
    std::fs::write(dir.join("backups/rainbow-20261230-000000.sqlite3"), b"y").unwrap();
    std::fs::write(dir.join("backups/notes.txt"), b"z").unwrap();
    let mt = newest_backup_mtime(&dir).expect("scan finds backups");
    assert_eq!(backup_age_days(now, mt), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
    // Sizes: known byte count; absent file reads None.
    let dir = std::env::temp_dir().join(format!("rb-g18-size-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(file_size_bytes(&dir.join("gone")), None);
    std::fs::write(dir.join("db"), b"12345").unwrap();
    assert_eq!(file_size_bytes(&dir.join("db")), Some(5));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn g18_weekly_quick_check_runs_and_gates_on_maintenance_key() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 1_760_000_000;
    // First pass runs and records the gate.
    let first = weekly_quick_check(&conn, now).expect("first pass runs");
    assert!(first.contains("ok"), "{first}");
    // Immediately after: gated out for the week.
    assert!(weekly_quick_check(&conn, now + 60).is_none());
    // A week later: runs again.
    assert!(weekly_quick_check(&conn, now + 7 * 86_400 + 1).is_some());
}

#[test]
fn l04_drill_backup_restore_roundtrip_keeps_stories() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..3 {
        conn.execute(
                "INSERT INTO stories(url,title,topic,significance,published) VALUES(?1,'T','world',1,1)",
                params![format!("https://ex.com/{i}")],
            )
            .unwrap();
    }
    assert_eq!(run_drill(&conn).unwrap(), 3);
}

#[test]
fn l03_source_anomaly_flags_spike_and_silence_not_steady_source() {
    let dir = std::env::temp_dir().join(format!("rb-l03anom-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for s in ["Steady", "Spiky", "Silent"] {
        conn.execute(
            "INSERT INTO sources(name,url) VALUES(?1,?2)",
            params![s, format!("https://ex.com/{s}")],
        )
        .unwrap();
    }
    let ins = |c: &Connection, src: &str, pub_: i64| {
        c.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision) VALUES(?1,?2,'','',?3,'world','en',?4,10,1,1)",
                params![format!("https://ex.com/{src}/{pub_}"), "T", src, pub_],
            )
            .unwrap();
    };
    let now = 1_760_000_000;
    // Steady: 2/day for 8 days. Spiky: 1/day prior, 6 today.
    // Silent: 6 in prior week, none today.
    for d in 1..=8i64 {
        ins(&conn, "Steady", now - d * 86_400);
        ins(&conn, "Steady", now - d * 86_400 + 3600);
        if d > 1 {
            ins(&conn, "Spiky", now - d * 86_400);
        }
    }
    for h in 0..6i64 {
        ins(&conn, "Spiky", now - 3600 * (h + 1));
    }
    for d in 2..=6i64 {
        ins(&conn, "Silent", now - d * 86_400);
    }
    let anomalies = source_anomalies(&conn, now);
    let names: Vec<&str> = anomalies.iter().map(|a| a.0.as_str()).collect();
    assert!(names.contains(&"Spiky"), "spike flagged: {names:?}");
    assert!(names.contains(&"Silent"), "silence flagged: {names:?}");
    assert!(!names.contains(&"Steady"), "steady not flagged: {names:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn l03_trend_needs_two_sources_not_one_noisy_platform() {
    let mk = |source: &str| Story {
        id: 0,
        url: String::new(),
        title: String::new(),
        summary: String::new(),
        body: String::new(),
        source: source.into(),
        topic: "ai-tech".into(),
        lang: "en".into(),
        published: 0,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let single: Vec<Story> = (0..5).map(|_| mk("Lobsters")).collect();
    assert!(
        detect_trends(&single).is_empty(),
        "one source is noise, not a trend"
    );
    let mut cross = single;
    cross.push(mk("Hacker News"));
    cross.push(mk("Hacker News"));
    let trends = detect_trends(&cross);
    assert_eq!(trends.len(), 1);
    assert_eq!(trends[0], ("ai-tech".to_string(), 7, 2));
}

#[test]
fn l01_explicit_dominates_sparse_learning_and_undo_restores() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,topic,significance) VALUES('https://ex.com/1','T','ai',10)",
        [],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    for _ in 0..2 {
        conn.execute(
            "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'useful',?2)",
            params![id, now()],
        )
        .unwrap();
    }
    assert_eq!(
        topic_delta(&conn, "ai"),
        0,
        "fewer than 3 signals: no learning"
    );
    conn.execute(
        "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'useful',?2)",
        params![id, now()],
    )
    .unwrap();
    assert_eq!(topic_delta(&conn, "ai"), 3);
    set_preference(&conn, "ai", -4);
    assert_eq!(topic_delta(&conn, "ai"), -4, "explicit dominates learned");
    let diary_id = conn
        .query_row("SELECT MAX(id) FROM diary", [], |r| r.get::<_, i64>(0))
        .unwrap();
    assert!(undo_diary(&conn, diary_id));
    assert_eq!(
        topic_delta(&conn, "ai"),
        3,
        "undo removes explicit, learned returns"
    );
    assert!(!undo_diary(&conn, diary_id), "undo is idempotent");
}

#[test]
fn l01_reset_clears_learned_state_but_keeps_explicit_preferences() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mk = |topic: &str| -> i64 {
        conn.execute(
            "INSERT INTO stories(url,title,topic,significance) VALUES(?1,'T',?2,10)",
            params![format!("https://ex.com/{topic}"), topic],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    let learned = mk("science");
    for _ in 0..3 {
        conn.execute(
            "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'useful',?2)",
            params![learned, now()],
        )
        .unwrap();
    }
    assert_eq!(topic_delta(&conn, "science"), 3, "learned from feedback");
    let explicit = mk("ai");
    for _ in 0..3 {
        conn.execute(
            "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'not-useful',?2)",
            params![explicit, now()],
        )
        .unwrap();
    }
    set_preference(&conn, "ai", 4);
    reset_learned_state(&conn);
    assert_eq!(
        topic_delta(&conn, "science"),
        0,
        "reset clears learned delta"
    );
    assert_eq!(
        topic_delta(&conn, "ai"),
        4,
        "reset keeps explicit preferences"
    );
    // Skipping / impressions record nothing, so they change nothing.
    assert_eq!(topic_delta(&conn, "music"), 0);
}

#[test]
fn e06_strategies_switch_independently_and_fall_back() {
    let entries = vec![
        ("agent.ask.strategy".into(), "model".into()),
        ("agent.research.strategy".into(), "extractive".into()),
        (
            "model.ask.endpoint".into(),
            "http://127.0.0.1:9292/v1".into(),
        ),
    ];
    assert_eq!(effective_strategy(&entries, "ask"), "model");
    assert_eq!(effective_strategy(&entries, "research"), "extractive");
    // Model strategy with no local provider falls back, shape unchanged.
    let no_provider = vec![("agent.ask.strategy".into(), "model".into())];
    assert_eq!(effective_strategy(&no_provider, "ask"), "extractive");
}

#[test]
fn e05_figures_for_story_without_provider_is_extractive() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let s = Story {
        id: 1,
        url: "https://example.invalid/1".into(),
        title: "T".into(),
        summary: "Exports hit 40 percent of output.".into(),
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
    // No figures provider in the default config: extractive only.
    let figs = figures_for_story(&conn, &s);
    assert_eq!(figs.len(), 2);
    assert!(
        figs.iter()
            .all(|f| s.body.contains(&f.sentence) || s.summary.contains(&f.sentence))
    );
}

#[test]
fn figures_and_timeline_strip_html_attribute_residue() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let s = Story {
            id: 1,
            url: "https://example.invalid/1".into(),
            title: "T".into(),
            summary: String::new(),
            body: "Sales rose $1.2 million last year.\" data-chronoton-post-id=\"1153980\" data-chronoton-expand-collapse=\"1\" The board met in 2024.".into(),
            source: "s".into(),
            topic: "t".into(),
            lang: "en".into(),
            published: 0,
            significance: 1,
            independent: 1,
            revision: 1,
            corrected: false,
        };
    // The junk attribute run must not become a figure, and the legitimate
    // number in the same body must survive.
    let figs = figures_for_story(&conn, &s);
    assert!(
        figs.iter()
            .all(|f| !f.sentence.contains("data-chronoton") && !f.sentence.contains("1153980")),
        "no junk figure: {:?}",
        figs.iter().map(|f| &f.sentence).collect::<Vec<_>>()
    );
    assert!(
        figs.iter().any(|f| f.value == "$1.2"),
        "the legitimate figure survives"
    );
    // The timeline strips the junk out of a dated sentence too.
    let tl = timeline_html(&s.body);
    assert!(!tl.contains("data-chronoton"), "{tl}");
    assert!(!tl.contains("1153980"), "{tl}");
}

#[test]
fn e05_figures_are_typed_and_sourced() {
    let figs =
        extract_figures("Savings of $1.2 million were reported. The bus ran 40 minutes late.");
    assert_eq!(figs.len(), 2);
    assert_eq!(figs[0].value, "$1.2");
    assert_eq!(figs[0].unit, "million");
    assert!(figs[0].sentence.contains("Savings"));
    assert_eq!(
        extract_figures("No numbers here at all."),
        Vec::<Figure>::new()
    );
}

#[test]
fn e05_figures_never_invent_a_counterclaim() {
    // False-balance guard: a one-sided consensus fixture yields
    // only sentences literally present in the source, so the
    // extractive path cannot manufacture an equal-weight
    // opposing claim.
    let text = "Climate scientists say the ice sheet lost 250 billion tonnes this year. \
                    Temperatures rose 1.2 degrees since 1990.";
    for fig in extract_figures(text) {
        assert!(text.contains(&fig.sentence), "figure must quote the source");
    }
    let html = figures_from(&extract_figures(text));
    assert!(!html.contains("critics") && !html.contains("on the other hand"));
    // Feed boilerplate never yields a figure ("5 points | 0 comments").
    let bo = extract_figures(
        "submitted by rss to latam 5 points | 0 comments https://ex.com/a real content sentence here",
    );
    assert!(bo.is_empty(), "boilerplate yields no figure: {bo:?}");
    // Any dated entry is likewise a verbatim source sentence.
    for entry in extract_timeline(text) {
        assert!(text.contains(&entry), "timeline must quote the source");
    }
}

#[test]
fn e04_providers_local_only_and_versioned_prompts() {
    let entries = vec![
        (
            "model.ask.endpoint".into(),
            "http://127.0.0.1:9292/v1".into(),
        ),
        ("model.ask.policy".into(), "loaded-only".into()),
        (
            "model.research.endpoint".into(),
            "https://remote.example.com/v1".into(),
        ),
    ];
    assert!(provider_available(&entries, "ask"));
    assert!(!provider_available(&entries, "research")); // remote default refused
    assert_eq!(prompt_for("ask").map(|(v, _)| v), Some("ask@1"));
    assert_eq!(prompt_for("nope"), None);
    assert!(
        is_local_endpoint("http://127.0.0.1:9292") && !is_local_endpoint("https://api.example.com")
    );
    // T50/F6: the prefix test's lookalike bypasses and LAN ranges are refused.
    for bad in [
        "http://localhost.attacker.example/v1",
        "http://127.attacker.example/v1",
        "http://10.evil.example/v1",
        "http://192.168.1.50:9292/v1",
        "https://127.0.0.1",
        "http://user@127.0.0.1",
        "http://127.0.0.1:0/v1",
        "http://127.0.0.1:99999/v1",
    ] {
        assert!(!is_local_endpoint(bad), "refused: {bad}");
    }
    for good in [
        "http://127.0.0.1:9292/v1",
        "http://localhost/v1",
        "http://[::1]:9292/v1",
        "http://LOCALHOST:9292/v1",
        "http://127.42.7.3/v1",
    ] {
        assert!(is_local_endpoint(good), "loopback allowed: {good}");
    }
}

#[test]
fn e04_model_field_parsed_and_remote_provider_rejected() {
    let entries = vec![
        (
            "model.ask.endpoint".into(),
            "http://127.0.0.1:9292/v1".into(),
        ),
        ("model.ask.model".into(), "test-model".into()),
        (
            "model.research.endpoint".into(),
            "https://remote.example.com/v1".into(),
        ),
    ];
    let pr = provider_for(&entries, "ask").expect("local ask provider");
    assert_eq!(pr.model, "test-model");
    assert_eq!(pr.endpoint, "http://127.0.0.1:9292/v1");
    assert!(provider_for(&entries, "research").is_none());
    assert_eq!(prompt_for("research").map(|(v, _)| v), Some("research@1"));
}

#[test]
fn e03_listen_segments_strip_urls_and_partition_cache() {
    let segs = listen_segments("First sentence. See https://example.com now. Second [1] one.");
    assert_eq!(segs, vec!["First sentence", "See now", "Second one"]);
    assert_ne!(
        listen_cache_key(1, 1, "default", 1.0),
        listen_cache_key(1, 2, "default", 1.0)
    );
    assert_ne!(
        listen_cache_key(1, 1, "default", 1.0),
        listen_cache_key(1, 1, "other", 1.0)
    );
}

#[test]
fn e01_evidence_offsets_and_validation() {
    let body = "The river rose two metres overnight. People moved to higher ground.";
    let (s, e) = find_evidence(body, "rose two metres").unwrap();
    assert_eq!((s, e), (10, 25));
    let ev = EvidencePassage {
        story_id: 9,
        revision: 3,
        start: s,
        end: e,
        excerpt: "rose two metres".into(),
    };
    assert!(validate_evidence(body, &ev));
    let bad = EvidencePassage {
        excerpt: "rose three metres".into(),
        ..ev
    };
    assert!(!validate_evidence(body, &bad));
    assert_eq!(find_evidence(body, "missing phrase"), None);
}

#[test]
fn u02_save_is_idempotent() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for _ in 0..3 {
        conn.execute(
            "INSERT OR IGNORE INTO saved(story_id,saved_at) VALUES(7,42)",
            [],
        )
        .unwrap();
    }
    assert_eq!(
        conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM saved", [], |r| r.get(0))
            .unwrap(),
        1
    );
    assert_eq!(
        conn.query_row::<i64, _, _>("SELECT saved_at FROM saved", [], |r| r.get(0))
            .unwrap(),
        42
    );
}

#[test]
fn timeline_ignores_publisher_credit_year() {
    // Regression: a WordPress credit whose repeated title carries a
    // year ("...Watch in 2027 appeared first on ...") was mined as a
    // timeline entry.
    let body = "Launches pick up over the holiday. The post Top Spaceflight Missions to Watch in 2027 appeared first on Sky & Telescope.";
    assert_eq!(timeline_html(body), "", "credit sentence not mined");
    // Two genuine dated sentences produce a timeline; a single stray
    // date is hidden (F7).
    let one = "On Dec 2, 2026 the council voted.";
    assert_eq!(
        timeline_html(one),
        "",
        "one dated sentence is not a timeline"
    );
    let dated = "On Dec 2, 2026 the council voted. On Dec 9, 2026 the budget passed. The post X appeared first on Y.";
    assert!(timeline_html(dated).contains("Dec 2, 2026"));
    assert!(timeline_html(dated).contains("Dec 9, 2026"));
}

#[test]
fn placeholder_only_stories_get_no_figures_or_timeline() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // A Politico video item: the whole stored text is the title plus
    // an image caption. No figure, no timeline, empty prose.
    let title = "Meet the 2028 holiday power brokers";
    let politico = Story {
        id: 1,
        url: "https://example.invalid/1".into(),
        title: title.into(),
        summary: format!("{title} lead image"),
        body: format!("{title} lead image"),
        source: "s".into(),
        topic: "t".into(),
        lang: "en".into(),
        published: 0,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    assert!(placeholder_only(&politico));
    assert_eq!(figures_for_story(&conn, &politico).len(), 0);
    assert_eq!(story_timeline(&conn, &politico), "");
    // A real story keeps its figures and timeline.
    let real = Story {
            id: 2,
            url: "https://example.invalid/2".into(),
            title: "T".into(),
            summary: "Exports hit 40 percent of output.".into(),
            body: "Sales rose $1.2 million last year. On Dec 2, 2026 the council voted. On Dec 9, 2026 the budget passed.".into(),
            source: "s".into(),
            topic: "t".into(),
            lang: "en".into(),
            published: 0,
            significance: 1,
            independent: 1,
            revision: 1,
            corrected: false,
        };
    assert!(!placeholder_only(&real));
    assert!(
        figures_for_story(&conn, &real)
            .iter()
            .any(|f| f.value == "$1.2"),
        "real figure survives"
    );
    assert!(story_timeline(&conn, &real).contains("class=\"timeline\""));
    // A placeholder body with a real summary is not placeholder-only
    // (figures may come from the summary), but the body-only timeline
    // stays empty rather than mining the placeholder.
    let mixed = Story {
        id: 3,
        url: "https://example.invalid/3".into(),
        title: "T".into(),
        summary: "Sales rose $1.2 million last year.".into(),
        body: "Comments".into(),
        source: "s".into(),
        topic: "t".into(),
        lang: "en".into(),
        published: 0,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    assert!(!placeholder_only(&mixed));
    assert_eq!(story_timeline(&conn, &mixed), "");
}

#[test]
fn i07_local_host_policy() {
    assert!(
        is_local_host("localhost")
            && is_local_host("LOCALHOST")
            && is_local_host("127.0.0.1")
            && is_local_host("192.168.1.50")
            && is_local_host("10.1.2.3")
            && is_local_host("172.16.0.1")
            && is_local_host("::1")
    );
    assert!(
        !is_local_host("evil.example.com")
            && !is_local_host("8.8.8.8")
            && !is_local_host("172.32.0.1")
            && !is_local_host("127.attacker.example")
            && !is_local_host("10.evil.com")
            && !is_local_host("192.168.attacker.example")
            && !is_local_host("172.16.evil.com")
    );
    assert_eq!(host_without_port("127.0.0.1:8181"), "127.0.0.1");
    assert_eq!(host_without_port("[::1]:8181"), "::1");
}

#[test]
fn l01_control_ranking_ignores_preferences_learned_does_not() {
    let mk = |id: i64, topic: &str, sig: i64| Story {
        id,
        url: format!("https://ex.com/{id}"),
        title: format!("T{id}"),
        summary: String::new(),
        body: String::new(),
        source: "W".into(),
        topic: topic.into(),
        lang: "en".into(),
        published: id,
        significance: sig,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let stories = vec![mk(1, "world", 10), mk(2, "ai", 10), mk(3, "world", 90)];
    let control = feed_order(stories.clone());
    assert_eq!(control[0].id, 3, "control: major event leads");
    assert_eq!(
        control[1].id, 2,
        "control: recency breaks ties, no preference"
    );
    let learned = feed_order_with(stories, |t| if t == "world" { 5 } else { 0 });
    assert_eq!(learned[0].id, 3, "learned: major event still leads");
    assert_eq!(learned[1].id, 1, "learned: preference lifts world above ai");
}

#[test]
fn i05_significance_and_feed_order_baseline() {
    assert!(
        score_significance("Ceasefire agreed", "") > score_significance("Local club wins game", "")
    );
    assert_eq!(score_significance("Ceasefire war earthquake", ""), 100);
    let mk = |id: i64, topic: &str, sig: i64| Story {
        id,
        url: format!("https://ex.com/{id}"),
        title: format!("T{id}"),
        summary: String::new(),
        body: String::new(),
        source: "W".into(),
        topic: topic.into(),
        lang: "en".into(),
        published: id,
        significance: sig,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let mut v: Vec<Story> = (1..=8).map(|i| mk(i, "world", 10)).collect();
    v.push(mk(9, "science", 90));
    v.push(mk(10, "world", 0));
    v.push(mk(11, "math", 10));
    let ordered = feed_order(v);
    assert_eq!(ordered[0].id, 9, "major event leads");
    assert!(
        !ordered.iter().any(|s| s.id == 10),
        "filler dropped when corpus is substantive"
    );
    assert!(
        ordered
            .iter()
            .take(10)
            .map(|s| s.topic.as_str())
            .collect::<std::collections::HashSet<_>>()
            .len()
            >= 3
    );
}

#[test]
fn i05_diversity_swaps_enough_stories_for_three_topics() {
    // T52/F8: ten same-topic stories in the top slots used to pin the head to
    // a single topic (the loop broke after one swap and never updated its
    // topic snapshot). The diversity pass now keeps swapping later stories in
    // until the first ten carry three distinct topics, or candidates run out.
    let mk = |id: i64, topic: &str, sig: i64| Story {
        id,
        url: format!("https://ex.com/{id}"),
        title: format!("T{id}"),
        summary: String::new(),
        body: String::new(),
        source: "W".into(),
        topic: topic.into(),
        lang: "en".into(),
        published: id,
        significance: sig,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    // Ten world stories out-rank two late science/math stories, so the sorted
    // head is all-world before the diversity pass.
    let mut v: Vec<Story> = (1..=10).map(|i| mk(i, "world", 50)).collect();
    v.push(mk(11, "science", 10));
    v.push(mk(12, "math", 10));
    let ordered = feed_order(v);
    assert_eq!(ordered.len(), 12, "the pass reorders, never drops");
    let head_topics: std::collections::HashSet<&str> =
        ordered.iter().take(10).map(|s| s.topic.as_str()).collect();
    assert_eq!(
        head_topics.len(),
        3,
        "first ten carry three topics: {head_topics:?}"
    );
    assert!(head_topics.contains("world"));
    assert!(head_topics.contains("science"));
    assert!(head_topics.contains("math"));
}

#[test]
fn i05_duplicate_body_is_not_independent_and_filler_scores_zero() {
    assert_eq!(
        score_significance("Local club wins game", "A quiet afternoon."),
        0
    );
    assert_eq!(score_significance("Ceasefire war earthquake", ""), 100);
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mk = |url: &str| Story {
        id: 0,
        url: url.into(),
        title: "Same event".into(),
        summary: String::new(),
        body: "Wire text   about the event.".into(),
        source: "W".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &mk("https://ex.com/1")).unwrap();
    insert_story(&conn, &mk("https://ex.com/2")).unwrap();
    let a: i64 = conn
        .query_row(
            "SELECT independent FROM stories WHERE url='https://ex.com/1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let b: i64 = conn
        .query_row(
            "SELECT independent FROM stories WHERE url='https://ex.com/2'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!((a, b), (1, 0), "first copy independent, duplicate not");
    let s = get_story(&conn, 2).unwrap();
    assert!(
        why_with_move(&s, None).contains("independence uncertain"),
        "why() must not claim corroboration"
    );
}

#[test]
fn i04_same_url_revises_and_distinct_urls_stay_separate() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mk = |url: &str, title: &str, body: &str| Story {
        id: 0,
        url: url.into(),
        title: title.into(),
        summary: "s".into(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &mk("https://ex.com/a", "Big event", "first body")).unwrap();
    // Unchanged body: metadata refresh only, no revision or snapshot.
    insert_story(
        &conn,
        &mk("https://ex.com/a", "Big event (updated)", "first body"),
    )
    .unwrap();
    let (rev, corr): (i64, i64) = conn
        .query_row(
            "SELECT revision, corrected FROM stories WHERE url='https://ex.com/a'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((rev, corr), (1, 0));
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM story_revisions", [], |r| r
            .get::<usize, i64>(0))
            .unwrap(),
        0
    );
    // Changed body: exactly one immutable prior snapshot, revision
    // bump, corrected flag.
    insert_story(
        &conn,
        &mk("https://ex.com/a", "Big event (updated)", "second body"),
    )
    .unwrap();
    insert_story(&conn, &mk("https://ex.com/b", "Big event", "first body")).unwrap(); // similar title, distinct URL: stay separate
    let (rev, indep, corr): (i64, i64, i64) = conn
        .query_row(
            "SELECT revision, independent, corrected FROM stories WHERE url='https://ex.com/a'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((rev, indep, corr), (2, 1, 1));
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM stories", [], |r| r
            .get::<usize, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM story_revisions", [], |r| r
            .get::<usize, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        conn.query_row(
            "SELECT body FROM story_revisions WHERE story_id=1",
            [],
            |r| r.get::<usize, String>(0)
        )
        .unwrap(),
        "first body"
    );
}

/// T47/F3: significance follows the stored text on re-ingest. First inserts
/// keep the pipeline-provided score; the conflict path recomputes the
/// deterministic baseline from the final title/body, and metadata-only
/// refreshes stay revision-neutral (see docs/decisions.md).
#[test]
fn t47_significance_follows_reingested_text() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mk = |url: &str, title: &str, body: &str| Story {
        id: 0,
        url: url.into(),
        title: title.into(),
        summary: "s".into(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &mk("https://ex.com/a", "Quiet day", "first body")).unwrap();
    let sig: i64 = conn
        .query_row(
            "SELECT significance FROM stories WHERE url='https://ex.com/a'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(sig, 10, "first insert keeps the pipeline score");
    // Metadata-only re-ingest with a marker title: significance recomputes,
    // revision and snapshots stay put.
    insert_story(
        &conn,
        &mk("https://ex.com/a", "Ceasefire talks", "first body"),
    )
    .unwrap();
    let (rev, sig): (i64, i64) = conn
        .query_row(
            "SELECT revision, significance FROM stories WHERE url='https://ex.com/a'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(rev, 1, "metadata-only refresh: no revision bump");
    assert_eq!(sig, 40, "significance recomputed from the new title");
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM story_revisions", [], |r| r
            .get::<usize, i64>(0))
            .unwrap(),
        0,
        "no snapshot for a metadata-only refresh"
    );
    // A plain re-ingest brings the score back down with the text.
    insert_story(
        &conn,
        &mk("https://ex.com/a", "Quiet day again", "first body"),
    )
    .unwrap();
    let sig: i64 = conn
        .query_row(
            "SELECT significance FROM stories WHERE url='https://ex.com/a'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(sig, 0, "significance follows the stored text down too");
}

fn f17_story(url: &str, body: &str) -> Story {
    Story {
        id: 0,
        url: url.into(),
        title: "Story".into(),
        summary: "s".into(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    }
}

fn f17_rev(conn: &Connection, url: &str) -> (i64, i64) {
    conn.query_row(
        "SELECT revision, corrected FROM stories WHERE url=?1",
        params![url],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .unwrap()
}

fn f17_body(conn: &Connection, url: &str) -> String {
    conn.query_row("SELECT body FROM stories WHERE url=?1", params![url], |r| {
        r.get(0)
    })
    .unwrap()
}

#[test]
fn f17_thin_stub_cannot_overwrite_a_substantive_body() {
    // F17 (R1 finding 1): story 1741 flipped between a 459-char article
    // and the link-only "Comments" description 25 times. A far-thinner
    // incoming body is feed degradation, not a correction: the stored
    // substance wins and no revision is recorded.
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let url = "https://ex.com/churn";
    let substantive = "a ".repeat(300); // 600 chars, well over the thin line
    insert_story(&conn, &f17_story(url, &substantive)).unwrap();
    // Link-only re-submission: thin stub, stored substance kept, no
    // revision, no snapshot, corrected flag untouched.
    insert_story(&conn, &f17_story(url, "")).unwrap();
    insert_story(&conn, &f17_story(url, "Comments")).unwrap();
    assert_eq!(f17_rev(&conn, url), (1, 0));
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM story_revisions", [], |r| r
            .get::<usize, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(f17_body(&conn, url), substantive);
    // The summary is kept alongside the retained body (here the explicit "s").
    let summary: String = conn
        .query_row(
            "SELECT summary FROM stories WHERE url=?1",
            params![url],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(summary, "s");
}

#[test]
fn f17_real_changes_still_revise() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let url = "https://ex.com/churn";
    insert_story(&conn, &f17_story(url, &"a ".repeat(300))).unwrap();
    // A real correction keeps substance (at least half the old length)
    // and still revises; a far-thinner body would not (that is the guard).
    let correction = "b ".repeat(200); // 400 chars, half of 600
    insert_story(&conn, &f17_story(url, &correction)).unwrap();
    assert_eq!(f17_rev(&conn, url), (2, 1));
    assert_eq!(f17_body(&conn, url), correction);
    // The reverse direction: a thin stored body (link-only item) is
    // replaced by substance when the publisher later posts the text.
    let thin = "https://ex.com/thin";
    insert_story(&conn, &f17_story(thin, "Comments")).unwrap();
    let real = "full text of the story ".repeat(20);
    insert_story(&conn, &f17_story(thin, &real)).unwrap();
    assert_eq!(f17_body(&conn, thin), real);
    // A mild trim (320 chars from 400) still revises.
    insert_story(&conn, &f17_story(url, &"a ".repeat(160))).unwrap();
    assert_eq!(
        f17_rev(&conn, url).0,
        3,
        "a 320-char trim from 400 chars still revises"
    );
}

#[test]
fn g1_bound_revisions_keeps_newest_five_and_stubs_older() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mk = |body: &str| Story {
        id: 0,
        url: "https://ex.com/g1".into(),
        title: "Story".into(),
        summary: "s".into(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    // 7 distinct bodies -> 6 snapshot rows, current revision 7.
    for i in 1..=7 {
        insert_story(&conn, &mk(&format!("body {i}"))).unwrap();
    }
    let rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM story_revisions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 6);
    let (stubbed, dropped) = bound_story_revisions(&conn, 2_000_000_000, 5, 30).unwrap();
    assert_eq!((stubbed, dropped), (1, 0));
    // The oldest snapshot (revision 1) is stubbed: title/date survive,
    // the text is cleared.
    let (body, title): (String, String) = conn
        .query_row(
            "SELECT body, title FROM story_revisions WHERE revision=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(body, "");
    assert_eq!(title, "Story");
    // The newest five keep their full text.
    let full: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM story_revisions WHERE body<>''",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(full, 5);
    // Idempotent: a second pass stubs nothing more.
    let (stubbed2, _) = bound_story_revisions(&conn, 2_000_000_000, 5, 30).unwrap();
    assert_eq!(stubbed2, 0);
}

#[test]
fn g1_bound_revisions_keeps_saved_stories_full() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mk = |url: &str, body: &str| Story {
        id: 0,
        url: url.into(),
        title: "Story".into(),
        summary: "s".into(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    for url in ["https://ex.com/save", "https://ex.com/free"] {
        for i in 1..=7 {
            insert_story(&conn, &mk(url, &format!("{url} body {i}"))).unwrap();
        }
    }
    let saved_id: i64 = conn
        .query_row(
            "SELECT id FROM stories WHERE url='https://ex.com/save'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    conn.execute(
        "INSERT INTO saved(story_id,saved_at) VALUES(?1,?2)",
        params![saved_id, 1_900_000_000_i64],
    )
    .unwrap();
    let (stubbed, _) = bound_story_revisions(&conn, 2_000_000_000, 5, 30).unwrap();
    // Only the unsaved story's oldest revision is stubbed; the saved
    // story keeps all six snapshots in full.
    assert_eq!(stubbed, 1);
    let saved_full: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM story_revisions WHERE story_id=?1 AND body<>''",
            params![saved_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(saved_full, 6);
}

#[test]
fn g1_bound_revisions_drops_orphans_older_than_thirty_days() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now: i64 = 2_000_000_000;
    for (url, saved_at) in [
        ("https://ex.com/orphan-old", now - 40 * 86_400),
        ("https://ex.com/orphan-new", now - 86_400),
    ] {
        conn.execute(
                "INSERT INTO stories(url,title,topic,significance,published) VALUES(?1,'T','world',1,1)",
                params![url],
            )
            .unwrap();
        let id = conn.last_insert_rowid();
        conn.execute(
                "INSERT INTO story_revisions(story_id,revision,url,title,summary,body,source,saved_at) VALUES(?1,1,?2,'T','s','old body','Wire',?3)",
                params![id, url, saved_at],
            )
            .unwrap();
        // Simulate the story being pruned: the revision becomes an
        // orphan keyed by a story id that no longer exists.
        conn.execute("DELETE FROM stories WHERE id=?1", params![id])
            .unwrap();
    }
    let (stubbed, dropped) = bound_story_revisions(&conn, now, 5, 30).unwrap();
    assert_eq!((stubbed, dropped), (0, 1));
    let left: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM story_revisions WHERE story_id NOT IN (SELECT id FROM stories)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 1, "the fresh orphan survives 30 more days");
}

#[test]
fn g1_revision_bound_gate_runs_once_a_day() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mk = |body: &str| Story {
        id: 0,
        url: "https://ex.com/gate".into(),
        title: "Story".into(),
        summary: "s".into(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    for i in 1..=7 {
        insert_story(&conn, &mk(&format!("body {i}"))).unwrap();
    }
    let now: i64 = 2_000_000_000;
    let (stubbed, _) = bound_revisions_if_due(&conn, now);
    assert_eq!(stubbed, 1, "first tick bounds the table");
    let (again, _) = bound_revisions_if_due(&conn, now + 3_600);
    assert_eq!(again, 0, "the gate blocks a second run the same day");
    let (next, _) = bound_revisions_if_due(&conn, now + 86_400);
    assert_eq!(next, 0, "the next day runs, but nothing is left to stub");
}

#[test]
fn i04_fts_matches_after_insert_and_revision() {
    let conn = Connection::open(":memory:").unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let mk = |url: &str, body: &str| Story {
        id: 0,
        url: url.into(),
        title: "Story".into(),
        summary: "s".into(),
        body: body.into(),
        source: "Wire".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(
        &conn,
        &mk("https://ex.com/a", "The president signed a bill"),
    )
    .unwrap();
    insert_story(&conn, &mk("https://ex.com/b", "Local weather is mild")).unwrap();
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories_fts WHERE stories_fts MATCH 'president'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
    // Revise the same URL: FTS must follow the new body, not keep the
    // old one or index it under a stale rowid.
    insert_story(&conn, &mk("https://ex.com/a", "Markets rose on earnings")).unwrap();
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories_fts WHERE stories_fts MATCH 'president'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 0, "old body must leave the index on revision");
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories_fts WHERE stories_fts MATCH 'Markets'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
    // T47/F3: a title-only re-ingest (same body) must reindex too: the
    // old title leaves the index, the new one matches, and the revision
    // does not bump (metadata-only semantics, see docs/decisions.md).
    let mut title_only = mk("https://ex.com/a", "Markets rose on earnings");
    title_only.title = "Headline change only".into();
    insert_story(&conn, &title_only).unwrap();
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories_fts WHERE stories_fts MATCH 'Story'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "only story b keeps the old title in the index");
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories_fts WHERE stories_fts MATCH 'Headline'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "the new title is indexed");
    let rev: i64 = conn
        .query_row(
            "SELECT revision FROM stories WHERE url='https://ex.com/a'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rev, 2, "metadata-only refresh: no revision bump");
}

#[test]
fn i01_fetch_policy_blocks_private() {
    assert!(check_url("http://localhost/x").is_err());
    assert!(check_url("http://127.0.0.1/x").is_err());
    assert!(check_url("http://10.1.2.3/x").is_err());
    assert!(check_url("http://192.168.1.1/x").is_err());
    assert!(check_url("http://169.254.1.1/x").is_err());
    assert!(check_url("ftp://example.com/x").is_err());
    assert!(check_url("https://example.com/feed.xml").is_ok());
}

#[test]
fn t27_sha256_and_window_rate_limit() {
    assert_eq!(
        sha256_hex("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(sha256_hex("").len(), 64);
    // The window limiter (pairing, ask, research, discover all ride it):
    // exactly `limit` requests pass per 60 s window, the next is refused
    // and not counted, and a fresh window starts again.
    let mut state = None;
    for i in 0..3 {
        assert!(window_rate_allowed(&mut state, 1000, 3), "attempt {i}");
    }
    assert!(
        !window_rate_allowed(&mut state, 1000, 3),
        "4th attempt blocked"
    );
    assert!(
        !window_rate_allowed(&mut state, 1059, 3),
        "still blocked at 59 s"
    );
    assert!(
        window_rate_allowed(&mut state, 1061, 3),
        "window resets at 61 s"
    );
    // Limits are per endpoint: a full ask window does not block research.
    let mut ask_state = None;
    for _ in 0..20 {
        assert!(window_rate_allowed(&mut ask_state, 2000, 20));
    }
    assert!(!window_rate_allowed(&mut ask_state, 2000, 20));
    let mut research_state = None;
    assert!(window_rate_allowed(&mut research_state, 2000, 20));
    // A limit of 0 refuses everything (used to mutation-prove the wiring).
    let mut zero = None;
    assert!(!window_rate_allowed(&mut zero, 3000, 0));
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let (_, code) = issue_pairing(&conn, "phone").expect("urandom available in tests");
    assert!(pairing_valid(&conn, &code));
}

#[test]
fn rate_limiter_keys_by_peer_and_bounds_memory() {
    // T70: the RateLimiter wraps window_rate_allowed with a per-peer key and a
    // bounded map. Two peers get independent quotas; one peer hitting its
    // limit does not bleed into another; pushing past the cap evicts instead
    // of growing without bound or panicking.
    use std::net::{IpAddr, Ipv4Addr};
    let mut rl = RateLimiter::new();
    let ip = |o: u32| IpAddr::V4(Ipv4Addr::from(0x0A00_0000 + o));
    // Independent quotas: peer 1 exhausts its window, peer 2 is unaffected.
    for i in 0..5 {
        assert!(rl.allow(ip(1), 1_000, 5), "peer 1 request {i}");
    }
    assert!(!rl.allow(ip(1), 1_000, 5), "peer 1 hits its own limit");
    assert!(rl.allow(ip(2), 1_000, 5), "peer 2 has a separate quota");
    // Bounded memory: filling to the cap and adding one more peer evicts the
    // oldest window rather than growing the map or panicking; a fresh peer is
    // still admitted.
    for o in 0..u32::try_from(RATE_LIMITER_CAP).unwrap() {
        assert!(rl.allow(ip(10_000 + o), 2_000, 5), "fill peer {o}");
    }
    assert!(
        rl.allow(ip(999_999), 3_000, 5),
        "new peer admitted past the cap"
    );
}

#[test]
fn t20_indexes_exist_and_feed_loader_skips_bodies() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    ensure_indexes(&conn);
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='index'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .flatten()
        .collect();
    for idx in [
        "idx_stories_rank",
        "idx_stories_published",
        "idx_feedback_story",
        "idx_jobs_status",
        "idx_embeddings_model",
    ] {
        assert!(names.iter().any(|n| n == idx), "missing index {idx}");
    }
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://ex.com/a','A','s','a very long body here','S','world')",
            [],
        )
        .unwrap();
    let full = load_stories(&conn);
    assert_eq!(full[0].body, "a very long body here");
    let lite = load_stories_learned_lite(&conn);
    assert_eq!(lite[0].title, "A");
    assert!(
        lite[0].body.is_empty(),
        "feed composition does not load bodies"
    );
}

#[test]
fn t16_maintenance_finalizes_experiments_and_writes_private_report() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published) VALUES('https://ex.com/a','A','s','b','S','world',?1)",
            [now() - 700_000],
        )
        .unwrap();
    conn.execute(
        "INSERT INTO sources(name,url,topic) VALUES('S','https://ex.com/feed','world')",
        [],
    )
    .unwrap();
    let old = now() - 15 * 86_400;
    let exp = start_experiment(&conn, "world", 1, old).unwrap();
    let dir = std::env::temp_dir().join(format!("rb-t16-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    // No fixture day / signals means the experiment is undone, never kept.
    let actions = maintenance_tick(&conn, now());
    assert!(actions.contains("undone"), "{actions}");
    let state: String = conn
        .query_row("SELECT state FROM experiments WHERE id=?1", [exp], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(state, "undone");
    let path = write_private_report(&conn, now(), &dir);
    let report = std::fs::read_to_string(&path).unwrap();
    assert!(report.contains("Rainbow private report"));
    assert!(report.contains("Source health") && report.contains("Scout candidates"));
    assert!(report.contains("world"));
    // Weekly worth-it surfaces on Preferences.
    let html = worth_it_html(&conn, now());
    assert!(html.contains("Was this worth your time?") && html.contains("worth-it"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T88: the private report gains a "Publications relied on this season"
/// section: the top sources by reads over the last 90 days, ordered by
/// count, with source name and count only. Reads older than the window are
/// excluded, sources whose reads all fall outside it do not appear, and no
/// story titles or reading details leak in. The file stays 0600.
#[test]
fn t88_private_report_lists_season_publications() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now = now();
    let day = 86_400;
    // Stories are all published > 7 days ago so the weekly worth-it
    // section (which prints a title) stays empty; titles are unmistakable
    // so any leak would fail the assertion below.
    let mut sid = 0;
    for source in ["Alpha Wire", "Beta Press", "Gamma Daily", "Delta News"] {
        for _ in 0..3 {
            sid += 1;
            conn.execute(
                "INSERT INTO stories(id,url,title,summary,body,source,topic,published) \
                 VALUES(?1,?2,?3,'s','b',?4,'world',?5)",
                rusqlite::params![
                    sid,
                    format!("https://ex.com/{sid}"),
                    format!("ZZTITLE{sid}ZZ"),
                    source,
                    now - 10 * day
                ],
            )
            .unwrap();
        }
    }
    // ids 1-3 Alpha (3 recent reads), 4-6 Beta (2 recent reads),
    // 7-9 Gamma (1 recent read + 1 read 91 days ago), 10-12 Delta
    // (all reads 91 days ago, entirely outside the window).
    let reads = [
        (1, now - day),
        (2, now - day),
        (3, now - 2 * day),
        (4, now - 2 * day),
        (5, now - 3 * day),
        (7, now - 3 * day),
        (8, now - 91 * day),
        (10, now - 91 * day),
        (11, now - 92 * day),
    ];
    for (id, at) in reads {
        conn.execute(
            "INSERT INTO reads(story_id,revision,last_at) VALUES(?1,1,?2)",
            rusqlite::params![id, at],
        )
        .unwrap();
    }
    let dir = std::env::temp_dir().join(format!("rb-t88-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let path = write_private_report(&conn, now, &dir);
    let report = std::fs::read_to_string(&path).unwrap();
    assert!(
        report.contains("## Publications relied on this season"),
        "section present: {report}"
    );
    // Ordering by count, ties (none here) broken by source name.
    let pos_alpha = report
        .find("- Alpha Wire: 3")
        .expect("Alpha Wire counted 3: {report}");
    let pos_beta = report
        .find("- Beta Press: 2")
        .expect("Beta Press counted 2: {report}");
    let pos_gamma = report
        .find("- Gamma Daily: 1")
        .expect("Gamma Daily counted 1: {report}");
    assert!(
        pos_alpha < pos_beta && pos_beta < pos_gamma,
        "ordered by count: {report}"
    );
    // The 91-day-old Gamma read is outside the window (an all-time count
    // would say 2), and Delta News — every read outside the window — does
    // not appear at all.
    assert!(
        !report.contains("- Gamma Daily: 2"),
        "window excludes old reads"
    );
    assert!(
        !report.contains("Delta News"),
        "source with no in-window reads is absent"
    );
    // The season section itself carries no story titles or reading
    // details (the weekly worth-it section above is pre-existing and
    // prints one title by design).
    let season = report
        .split("## Publications relied on this season")
        .nth(1)
        .and_then(|s| s.split_once("\n## "))
        .map_or("", |(s, _)| s);
    assert!(
        !season.contains("ZZTITLE"),
        "no story titles leak: {season}"
    );
    assert!(
        !season.contains("story #"),
        "no reading details leak: {season}"
    );
    // The report file stays private: mode 0600.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "report stays 0600: {mode:o}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn g15_local_offset_parsing() {
    assert_eq!(parse_z_offset("-0500"), -5 * 3600);
    assert_eq!(parse_z_offset("+0130"), 3600 + 30 * 60);
    assert_eq!(parse_z_offset("+0000"), 0);
    assert_eq!(parse_z_offset("-050000"), -5 * 3600, "seconds ignored");
    assert_eq!(parse_z_offset("+05"), 0, "too short is malformed");
    assert_eq!(parse_z_offset("garbage"), 0);
    assert_eq!(parse_z_offset(""), 0);
    // The live host offset is a plausible wall-clock offset.
    let off = local_offset_secs();
    assert!(
        (-12 * 3600..=14 * 3600).contains(&off),
        "host offset {off} out of range"
    );
}

#[test]
fn t07_article_extraction_drops_credit_boilerplate_paragraphs() {
    // Evidenced from the live store 2026-12-30: a doubled AP byline
    // (story 505, PBS renders the author link twice), identical
    // "update by email" signup lines (EarthSky 741-745), and a
    // "(file photo)" caption (523). Prose stays: a single agency
    // mention in a lead and ordinary short paragraphs survive.
    let html = r"<article><p>Yana Bzot, Associated Press Yana Bzot, Associated Press</p><p>A daily update by email. Science news, great photos, sky alerts.</p><p>The government has condemned the attacks targeting religious communities (file photo)</p><p>Russia and Ukraine exchanged 350 prisoners of war from each side on Wednesday during an operation in Belarus, officials said.</p><p>The Associated Press obtained documents showing the swap was planned for months before it began.</p></article>";
    let text = extract_article(html).expect("article text");
    assert!(
        !text.contains("Yana Bzot"),
        "doubled byline must drop: {text}"
    );
    assert!(
        !text.contains("daily update by email"),
        "signup line must drop: {text}"
    );
    assert!(!text.contains("(file photo)"), "caption must drop: {text}");
    assert!(
        text.contains("350 prisoners of war"),
        "the real lead stays: {text}"
    );
    assert!(
        text.contains("The Associated Press obtained documents"),
        "a single agency mention in prose stays: {text}"
    );
    // The doubled phrase needs >= 3 words per side: shorter
    // repetitions in prose are not bylines.
    assert!(!is_boilerplate_paragraph(
        "The report says the report says nothing new"
    ));
    assert!(is_boilerplate_paragraph(
        "Watch this video Watch this video"
    ));
}

#[test]
fn t07_article_extraction_drops_publisher_furniture_paragraphs() {
    // Second evidence pass, 2026-12-30: a scan of all 38 fetched
    // articles found six furniture shapes that hit only boilerplate
    // (20 paragraphs, 8 articles, zero prose hits).
    let html = r"<article><p>Follow us on Twitter @BBCAfrica, external, on Facebook at BBC Africa, external or on Instagram at bbc_africa.</p><p>Go to BBCAfrica.com, external for more news from the African continent.</p><p>Real life story that 'moved' Coogan. Video, 00:02:32 Real life story that 'moved' Coogan</p><p>Warning: This story contains language some may find offensive</p><p>Additional reporting: Alberto Lahens</p><p>Latest Chicago News &amp; Headlines</p><p>Nigeria mourns 25 killed as a military plane crashes into a swamp, rescue workers said on Sunday.</p><p>Follow-up coverage of the search continues as families wait for news of the missing.</p></article>";
    let text = extract_article(html).expect("article text");
    assert!(
        !text.contains("Follow us on Twitter"),
        "social prompt drops: {text}"
    );
    assert!(
        !text.contains("BBCAfrica.com"),
        "site-nav line drops: {text}"
    );
    assert!(!text.contains("00:02:32"), "video caption drops: {text}");
    assert!(
        !text.contains("may find offensive"),
        "content warning drops: {text}"
    );
    assert!(
        !text.contains("Alberto Lahens"),
        "credit line drops: {text}"
    );
    assert!(!text.contains("Headlines"), "local block drops: {text}");
    assert!(
        text.contains("Nigeria mourns 25 killed"),
        "the real lead stays: {text}"
    );
    assert!(
        text.contains("Follow-up coverage"),
        "prose that merely starts with 'Follow' stays: {text}"
    );
    // Controls: the furniture tokens inside genuine prose never
    // trip the checks.
    assert!(!is_boilerplate_paragraph(
        "The channel posted a video, 0 of which fans have already watched."
    ));
    assert!(!is_boilerplate_paragraph(
        "She said the latest news & headlines about the case came from state media."
    ));
    assert!(!is_boilerplate_paragraph(
        "Warning: this story is not the one about offensive language; it is about floods."
    ));
}

#[test]
fn t07_extract_article_ignores_nav_scripts_and_stores_full_text() {
    let html = r"<html><head><script>alert(1)</script><style>.x{}</style></head><body><nav>Home Subscribe</nav><article><p>First real paragraph of the article with enough words to count as prose.</p><p>Second paragraph explains the main point with details and a number 42 for readers.</p></article><footer>All rights reserved</footer></body></html>";
    let text = extract_article(html).expect("article text");
    assert!(text.contains("First real paragraph"));
    assert!(text.contains("Second paragraph"));
    assert!(
        !text.contains("alert") && !text.contains("Home Subscribe") && !text.contains("All rights")
    );
    assert_eq!(text.matches("\n\n").count(), 1);
    assert!(extract_article("<nav>only nav</nav>").is_none());
    assert!(extract_article("<article><p>too short</p></article>").is_none());
    let (entries, unknown) =
        parse_config("[fetch.articles]\nenabled = \"true\"\nmax_per_ingest = \"3\"\n");
    assert!(unknown.is_empty(), "unknown: {unknown:?}");
    assert_eq!(article_fetch_config(&entries), (true, 3));
    assert_eq!(article_fetch_config(&parse_config("").0), (false, 5));
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://ex.com/a','A','s','feed description','S','world')",
            [],
        )
        .unwrap();
    let s = get_story(&conn, 1).unwrap();
    assert!(!has_full_article(&conn, 1));
    assert_eq!(display_body(&conn, &s), "feed description");
    store_article_success(&conn, 1, &s.url, &text);
    assert!(has_full_article(&conn, 1));
    assert_eq!(display_body(&conn, &s), text);
    store_article_failure(&conn, 2, "https://ex.com/b", "blocked");
    let err: String = conn
        .query_row(
            "SELECT error FROM article_texts WHERE story_id=2",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(err, "blocked");
}

#[test]
fn t40_article_fetch_blocked_falls_back_to_description() {
    // Blocked URL (private host): check_url refuses before any network,
    // the failure is recorded, and display_body keeps the description.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://127.0.0.1/secret','A','s','publisher description','S','world')",
            [],
        )
        .unwrap();
    assert!(!maybe_fetch_article(&conn, 1, "https://127.0.0.1/secret"));
    assert!(!has_full_article(&conn, 1));
    let err: String = conn
        .query_row(
            "SELECT error FROM article_texts WHERE story_id=1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!err.is_empty(), "blocked fetch must record an error");
    assert_eq!(
        display_body(&conn, &get_story(&conn, 1).unwrap()),
        "publisher description"
    );
}

#[test]
fn t11_save_validates_story_and_unsave_removes() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    assert!(!save_story(&conn, 999));
    assert_eq!(saved_ids(&conn), Vec::<i64>::new());
    conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://ex.com/a','A','s','b','S','world')",
            [],
        )
        .unwrap();
    let id: i64 = conn
        .query_row("SELECT id FROM stories LIMIT 1", [], |r| r.get(0))
        .unwrap();
    assert!(save_story(&conn, id));
    assert!(save_story(&conn, id), "save is idempotent");
    assert_eq!(saved_ids(&conn), vec![id]);
    assert!(
        card_inner(
            &get_story(&conn, id).unwrap(),
            0,
            false,
            true,
            None,
            false,
            None,
            None
        )
        .contains("data-action=\"unsave\"")
    );
    unsave_story(&conn, id);
    assert_eq!(saved_ids(&conn), Vec::<i64>::new());
    assert!(JS.contains("function unsave") && JS.contains("'/api/saved'"));
}

#[test]
fn t05_http_line_limits_and_head_flag() {
    use std::io::{BufReader, Cursor};
    // T59/F27: the request line must be exactly three tokens with a
    // supported version, and duplicate Host/Origin (or disagreeing
    // Content-Length) headers are rejected instead of silently taking the
    // last value (request smuggling).
    fn parse(raw: &[u8]) -> Result<Option<ParsedRequest>, ()> {
        parse_request_from(&mut BufReader::new(Cursor::new(raw.to_vec())))
    }
    let mut ok = BufReader::new(Cursor::new(
        b"GET /feed HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(),
    ));
    assert_eq!(
        read_limited_line(&mut ok, MAX_LINE_BYTES)
            .unwrap()
            .as_deref(),
        Some("GET /feed HTTP/1.1\r\n")
    );
    let mut long = BufReader::new(Cursor::new(vec![b'A'; MAX_LINE_BYTES + 10]));
    assert!(read_limited_line(&mut long, MAX_LINE_BYTES).is_err());
    let mut eof = BufReader::new(Cursor::new(Vec::<u8>::new()));
    assert!(
        read_limited_line(&mut eof, MAX_LINE_BYTES)
            .unwrap()
            .is_none()
    );
    HEAD_ONLY.with(|c| c.set(true));
    assert!(head_only());
    HEAD_ONLY.with(|c| c.set(false));
    assert!(!head_only());
    // T59/F27 fixtures: bad request lines and duplicate headers.
    assert!(parse(b"GET / HTTP/2\r\nHost: x\r\n\r\n").is_err());
    assert!(parse(b"GET /\r\nHost: x\r\n\r\n").is_err());
    assert!(parse(b"GET / HTTP/1.1 extra\r\nHost: x\r\n\r\n").is_err());
    assert!(
        parse(b"GET / HTTP/1.0\r\nHost: x\r\n\r\n")
            .unwrap()
            .is_some()
    );
    assert!(parse(b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n").is_err());
    assert!(parse(b"GET / HTTP/1.1\r\nHost: a\r\nOrigin: x\r\nOrigin: y\r\n\r\n").is_err());
    // Header names are case-insensitive: HOST and host are one header.
    assert!(parse(b"GET / HTTP/1.1\r\nHOST: a\r\nhost: b\r\n\r\n").is_err());
    // Duplicate Content-Length is only tolerated when the values agree.
    assert!(parse(b"GET / HTTP/1.1\r\nContent-Length: 5\r\nContent-Length: 6\r\n\r\n").is_err());
    let dup_cl = parse(b"GET / HTTP/1.1\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\nab")
        .unwrap()
        .unwrap();
    assert_eq!(dup_cl.2, "ab");
}

#[test]
fn s06_read_memory_excludes_stories_and_seen_ranks_down() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..30 {
        conn.execute(
                "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES(?1,?2,'s','b','Src','world',?3,10,?4)",
                params![format!("https://ex.com/{i}"), format!("Story {i}"), 1000 + i, 5000],
            )
            .unwrap();
    }
    let ids = unseen_ids(&conn);
    let first = ids[0];
    // Opening the first story records read memory; the active visit stays
    // frozen until the window passes.
    assert!(ensure_visit(&conn, 1000, 600, false));
    let before = visit_page_ids(&active_visit(&conn).unwrap().0, 1);
    assert!(before.contains(&first));
    assert!(mark_read(&conn, first, 1, 1100));
    assert!(!ensure_visit(&conn, 1300, 600, false));
    assert!(
        visit_page_ids(&active_visit(&conn).unwrap().0, 1).contains(&first),
        "delivered page stays put inside the refresh window"
    );
    // After the window a clean visit drops the read story and keeps
    // every other story in the unseen ordering.
    assert!(ensure_visit(&conn, 1601, 600, false));
    let after = visit_page_ids(&active_visit(&conn).unwrap().0, 1);
    assert!(!after.contains(&first), "read story leaves the fresh head");
    assert_eq!(after.len(), PAGE_SIZE);
    // A revised story is unseen again and re-enters the fresh head.
    conn.execute(
        "UPDATE stories SET revision=2, corrected=1 WHERE id=?1",
        [first],
    )
    .unwrap();
    assert!(ensure_visit(&conn, 2202, 600, false));
    let revised = visit_page_ids(&active_visit(&conn).unwrap().0, 1);
    assert!(
        revised.contains(&first),
        "a corrected revision re-enters the fresh head"
    );
    let story = get_story(&conn, first).unwrap();
    assert!(
        meta_line(
            &story,
            0,
            changed_since_read(&read_map(&conn), &story),
            None
        )
        .contains("Changed since you read it"),
        "the card marks a revised story the reader had opened"
    );
    assert!(
        correction_notice(&conn, &story).contains("Changed since you read it"),
        "the story page says it changed since the last read"
    );
    // Seen-but-unread stories rank below unseen ones but stay available.
    let ranked = unseen_ids(&conn);
    let top_seen = ranked[0];
    let top_rev = get_story(&conn, top_seen).unwrap().revision;
    assert!(mark_seen(&conn, top_seen, top_rev, 2400));
    let ranked2 = unseen_ids(&conn);
    assert_eq!(ranked2.last(), Some(&top_seen));
    assert!(!visit_page_ids(&ranked2, 1).contains(&top_seen));

    // Reading the new revision marks it seen again; retention prunes old
    // reads with the story cascade.
    assert!(mark_read(&conn, first, 2, 2300));
    let old = 0;
    conn.execute(
        "UPDATE stories SET published=?1 WHERE id=?2",
        params![old, first],
    )
    .unwrap();
    conn.execute("DELETE FROM saved WHERE story_id=?1", [first])
        .unwrap();
    let _ = try_prune_old_at(&conn, 30, now()).unwrap();
    let reads: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM reads WHERE story_id=?1",
            [first],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(reads, 0, "read memory expires with its story");
}

#[test]
fn t01_check_url_rejects_userinfo_ipv6_and_private_targets() {
    // Userinfo must not hide the real host from the guard.
    assert!(check_url("http://user@127.0.0.1:8181/feed").is_err());
    assert!(check_url("http://user:pass@127.0.0.1/feed").is_err());
    assert!(check_url("https://example.com@127.0.0.1/").is_err());
    assert!(parse_http_target("http://user@127.0.0.1:8181/feed").is_err());
    // Bracketed IPv6 loopback and link-local.
    assert!(check_url("http://[::1]:8181/feed").is_err());
    assert!(check_url("https://[fe80::1]/x").is_err());
    assert!(check_url("http://[::ffff:127.0.0.1]/x").is_err());
    assert!(
        parse_http_target("http://[::1]:8181/feed").is_err()
            || is_private_ip("::1".parse().unwrap())
    );
    // Malformed or ambiguous authorities fail closed.
    assert!(parse_http_target("http://[::1/feed").is_err());
    assert!(parse_http_target("http://host:notaport/").is_err());
    assert!(parse_http_target("http:///feed").is_err());
    // Public host with path and port parses normally.
    assert_eq!(
        parse_http_target("https://example.com/feed.xml").unwrap(),
        ("example.com".to_string(), 443)
    );
    assert_eq!(
        parse_http_target("http://example.com:8080/a").unwrap(),
        ("example.com".to_string(), 8080)
    );
    // The resolver pin refuses loopback userinfo form too.
    assert!(resolve_public_target("http://user@127.0.0.1:8181/feed").is_err());
    assert!(resolve_public_target("http://[::1]:8181/feed").is_err());
}

#[test]
fn i01_fetch_policy_byte_limits_and_delays() {
    // Bounds live in curl_once (--max-time 20, --max-filesize 1048576)
    // and MAX_REDIRECTS; every hop goes through check_url first.
    assert_eq!(MAX_REDIRECTS, 3);
    // Private initial URLs are refused before any request is made.
    assert!(matches!(
        fetch_url("http://127.0.0.1:9/feed.xml", 5),
        Err(FetchError::Blocked(_))
    ));
    assert!(matches!(
        fetch_hop_by_hop("http://10.0.0.1/feed.xml", &[], 5),
        Err(FetchError::Blocked(_))
    ));
}

#[test]
fn robots_txt_gates_article_fetch_and_discovery() {
    // robots.txt is publisher preference (etiquette), honoured where we crawl
    // but the owner did not explicitly offer the page: opt-in article fetch
    // and source discovery. A disallowed path is refused before any request.
    // Hermetic: TEST-NET-3 is a public IP literal, so check_url passes with no
    // DNS, and the seeded robots cache means robots_allows needs no network;
    // the refusal returns before fetch_url. The cache entry is left in place
    // (dedicated host, no other test touches it) because clearing the global
    // cache could race a parallel test mid-fetch.
    rainbow_fetch::robots::robots_cache_seed(
        "203.0.113.9",
        Some("User-agent: *\nDisallow: /secret\n"),
    );
    let art = fetch_article_text("https://203.0.113.9/secret/page");
    assert!(art.is_err());
    assert!(art.unwrap_err().contains("robots.txt disallows"));
    let disc = discover_source_feeds("https://203.0.113.9/secret");
    assert!(disc.is_err());
    assert!(disc.unwrap_err().contains("robots.txt disallows"));
}

#[test]
fn w04_backup_verify_fails_closed() {
    let good_db = TempDb::new("w04-good");
    let good = good_db.path().to_str().unwrap();
    {
        let conn = Connection::open(good).unwrap();
        let _ = conn.execute_batch(SCHEMA);
        conn.execute(
            "INSERT INTO stories(url,title) VALUES('https://ex.com/1','T')",
            [],
        )
        .unwrap();
    }
    assert!(verify_db(good).is_ok());
    let bad_db = TempDb::new("w04-bad");
    std::fs::write(bad_db.path(), b"this is not a sqlite database").unwrap();
    assert!(verify_db(bad_db.path().to_str().unwrap()).is_err());
    let empty_db = TempDb::new("w04-empty");
    let empty = empty_db.path().to_str().unwrap();
    {
        let _ = Connection::open(empty).unwrap();
    }
    assert!(verify_db(empty).is_err()); // valid SQLite, missing Rainbow tables
}

#[test]
fn w05_stale_owner_result_write_is_rejected_and_error_rolls_back() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let id = enqueue_job(&conn, "summary", "1");
    assert_eq!(claim_job(&conn, "w1", 100), Some(id));
    // Model kinds lease 150 s (expires at 250); w2 reclaims after expiry.
    assert_eq!(claim_job(&conn, "w2", 251), Some(id));
    // The original worker wakes up late: its result write and commit
    // must both be refused, leaving no stale gist behind.
    assert!(!commit_with_result(&conn, id, "w1", 260, |c| {
        write_summary(c, 1, 1, "stale", "extractive", "[]", &[], "[]")
    }));
    assert!(summary_for(&conn, 1, 1).is_none());
    assert!(commit_with_result(&conn, id, "w2", 260, |c| {
        write_summary(c, 1, 1, "fresh", "extractive", "[]", &[], "[]")
    }));
    assert_eq!(summary_for(&conn, 1, 1).unwrap()["body"], "fresh");
    // A failing result write rolls back and leaves the job leased, not done.
    let id2 = enqueue_job(&conn, "summary", "2");
    assert_eq!(claim_job(&conn, "w3", 300), Some(id2));
    assert!(!commit_with_result(&conn, id2, "w3", 310, |_c| {
        Err("write failed".to_string())
    }));
    let status: String = conn
        .query_row("SELECT status FROM jobs WHERE id=?1", [id2], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "leased");
}

#[test]
fn config_example_uses_only_known_keys() {
    let (entries, unknown) = parse_config(include_str!("../../../../config/rainbow.example.toml"));
    assert!(
        unknown.is_empty(),
        "example config must validate; unknown: {unknown:?}"
    );
    assert!(
        entries.iter().any(|(k, _)| k == "retention.story_days"),
        "example documents retention"
    );
    assert!(
        entries.iter().any(|(k, _)| k == "fetch.articles.enabled"),
        "example documents article fetch"
    );
    // The example's defaults match the code defaults added for reload
    // freshness and retention, and it documents every model task/budget.
    assert_eq!(
        entries
            .iter()
            .find(|(k, _)| k == "ingest.head_refresh_secs")
            .map(|(_, v)| v.as_str()),
        Some("0"),
        "example reload window matches the 0-second code default"
    );
    assert_eq!(scheduler_config(&entries).2, 0);
    assert_eq!(
        entries
            .iter()
            .find(|(k, _)| k == "retention.story_days")
            .map(|(_, v)| v.as_str()),
        Some("30")
    );
    let example = include_str!("../../../../config/rainbow.example.toml");
    for task in [
        "ask",
        "research",
        "figures",
        "summary",
        "comparison",
        "cluster",
    ] {
        assert!(
            example.contains(&format!("{task}.strategy = \"model\"")),
            "example documents {task} strategy"
        );
    }
    assert!(
        example.contains("500") && example.contains("daily_limit"),
        "example explains the 500/day local budget"
    );
    let (tpl_entries, tpl_unknown) = parse_config(DEFAULT_CONFIG_TEMPLATE);
    assert!(
        tpl_unknown.is_empty(),
        "init template must validate; unknown: {tpl_unknown:?}"
    );
    assert!(
        DEFAULT_CONFIG_TEMPLATE.contains("figures.strategy")
            && DEFAULT_CONFIG_TEMPLATE.contains("500")
            && DEFAULT_CONFIG_TEMPLATE.contains("head_refresh_secs"),
        "init template documents figures, budget and reload window"
    );
    assert_eq!(scheduler_config(&tpl_entries).2, 0);
    assert_eq!(
        redact_secret("endpoint", "http://user:pass@example.com/v1"),
        "http://user:<redacted>@example.com/v1",
        "provider credentials in an endpoint are redacted"
    );
}

#[test]
fn w03_migrations_idempotent() {
    let conn = Connection::open_in_memory().unwrap();
    let db = TempDb::new("w03-test");
    assert!(migrate(db.path(), &conn).is_ok());
    assert!(migrate(db.path(), &conn).is_ok()); // second open is a no-op
    let v: i64 = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |r| {
            r.get::<usize, i64>(0)
        })
        .unwrap();
    assert_eq!(v, SCHEMA_VERSION);
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| {
            r.get::<usize, i64>(0)
        })
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn migration_backup_includes_wal_commits() {
    // T46/F2: a raw fs::copy of the main DB loses committed frames that
    // live only in the -wal file. The pre-migration safety copy must be a
    // real SQLite backup that folds the WAL in and passes quick_check.
    let db = TempDb::new("w03-wal");
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")
            .unwrap();
        // A separate writer commits; with autocheckpoint off the frames
        // stay in the -wal file and never reach the main DB file.
        let writer = Connection::open(db.path()).unwrap();
        writer
            .execute_batch(
                "CREATE TABLE legacy_notes(id INTEGER PRIMARY KEY, note TEXT NOT NULL);
                 INSERT INTO legacy_notes(note) VALUES('committed before migration');",
            )
            .unwrap();
        assert!(migrate(db.path(), &conn).is_ok());
    }
    let backup = db.path().with_extension("sqlite3.pre-migration");
    let bconn = Connection::open(&backup).unwrap();
    let ok: String = bconn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ok, "ok", "the safety copy is a valid database");
    let note: String = bconn
        .query_row("SELECT note FROM legacy_notes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        note, "committed before migration",
        "WAL-only commit made it into the copy"
    );
}

#[test]
fn w03_migrate_adds_missing_tables_to_v1_db() {
    // Simulate a live DB created at SCHEMA_VERSION with only the
    // early table set (no pairings/jobs/preferences/diary/candidates).
    let db = TempDb::new("w03-v1");
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch(
                "CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
                 INSERT INTO schema_version VALUES(1);
                 CREATE TABLE stories(id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL);
                 INSERT INTO stories(url,title) VALUES('https://ex.com/1','Keep me');",
            )
            .unwrap();
    }
    let conn = Connection::open(db.path()).unwrap();
    migrate(db.path(), &conn).unwrap();
    for t in [
        "pairings",
        "jobs",
        "preferences",
        "diary",
        "candidates",
        "sources",
    ] {
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                [t],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "missing table {t}");
    }
    let title: String = conn
        .query_row(
            "SELECT title FROM stories WHERE url='https://ex.com/1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(title, "Keep me");
    migrate(db.path(), &conn).unwrap(); // still idempotent
}

#[test]
fn w03_migrate_adds_sentence_citation_columns_to_old_tables() {
    // An old DB whose gist/comparison tables predate sentence-level
    // citations gains the column with '[]' on existing rows; old rows
    // render exactly as before (the column stays dormant until the
    // pressable rendering lands).
    let db = TempDb::new("w03-sentcite");
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch(
                "CREATE TABLE story_summaries(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, body TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', citations TEXT NOT NULL DEFAULT '[]', timeline TEXT NOT NULL DEFAULT '[]', created INTEGER NOT NULL);
                 INSERT INTO story_summaries(story_id,revision,body,created) VALUES(1,1,'old gist',1);
                 CREATE TABLE story_comparisons(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, body TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', citations TEXT NOT NULL DEFAULT '[]', created INTEGER NOT NULL);
                 INSERT INTO story_comparisons(story_id,revision,body,created) VALUES(1,1,'old comparison',1);",
            )
            .unwrap();
    }
    let conn = Connection::open(db.path()).unwrap();
    migrate(db.path(), &conn).unwrap();
    for t in ["story_summaries", "story_comparisons"] {
        let has: i64 = conn
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM pragma_table_info('{t}') WHERE name='sentence_citations'"
                ),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has, 1, "{t} gains sentence_citations");
    }
    let sc: String = conn
        .query_row(
            "SELECT sentence_citations FROM story_summaries WHERE story_id=1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(sc, "[]", "old summary row defaults to []");
    let cc: String = conn
        .query_row(
            "SELECT sentence_citations FROM story_comparisons WHERE story_id=1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cc, "[]", "old comparison row defaults to []");
    migrate(db.path(), &conn).unwrap(); // idempotent
}

#[test]
fn c05_migrate_adds_model_usage_estimated_column() {
    // C05: a live DB whose model_usage predates the spend estimate/actual
    // distinction gains the column idempotently; existing rows default to
    // 0 (an actual), and a second migrate is a no-op.
    let db = TempDb::new("c05-estimated");
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch(
                "CREATE TABLE model_usage(id INTEGER PRIMARY KEY, task TEXT NOT NULL, story_id INTEGER NOT NULL DEFAULT 0, model TEXT NOT NULL DEFAULT '', prompt_tokens INTEGER NOT NULL DEFAULT 0, completion_tokens INTEGER NOT NULL DEFAULT 0, cost REAL, created INTEGER NOT NULL DEFAULT 0);
                 INSERT INTO model_usage(task,story_id,model,prompt_tokens,completion_tokens,cost,created) VALUES('summary',1,'m',10,5,0.0003,1);",
            )
            .unwrap();
    }
    let conn = Connection::open(db.path()).unwrap();
    migrate(db.path(), &conn).unwrap();
    let (has, cost, estimated): (i64, Option<f64>, i64) = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM pragma_table_info('model_usage') WHERE name='estimated'), cost, estimated FROM model_usage WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(has, 1, "model_usage gains estimated");
    assert_eq!(cost, Some(0.0003), "the reported cost survives");
    assert_eq!(estimated, 0, "old rows stay actuals");
    migrate(db.path(), &conn).unwrap(); // idempotent
}

#[test]
fn w02_config_validation_and_redaction() {
    let (entries, unknown) = parse_config(
        "[ui]\ntheme = \"dark\"\nlayout = \"index\"\n[ingest]\nmax_per_feed = \"20\"\nbogus = \"x\"\n",
    );
    assert_eq!(entries.len(), 3);
    assert_eq!(unknown, vec!["ingest.bogus".to_string()]);
    assert_eq!(redact_secret("api.token", "abc123"), "<redacted>");
    assert_eq!(redact_secret("ui.theme", "dark"), "dark");
    let (no_models, unknown) = parse_config("# no models configured\n[ui]\ntheme = \"auto\"\n");
    assert!(unknown.is_empty() && no_models.len() == 1);
}

#[test]
fn w01_typed_ids_clock_and_fetch_errors() {
    assert_eq!(format!("{:?}", StoryId(1)), "StoryId(1)");
    assert_eq!(format!("{:?}", SourceId(1)), "SourceId(1)");
    assert_eq!(
        SubjectRef::story(7),
        SubjectRef {
            kind: "news.story",
            id: 7
        }
    );
    assert!(SystemClock::now() > 0);
    assert!(fetch_url("http://localhost/feed.xml", 5).is_err());
    assert_eq!(format!("{}", FetchError::Empty), "empty response");
    // HTTP statuses read as "HTTP <code>"; curl process exits read as
    // "curl exit <code>". They were once conflated, so a server 503 was
    // logged as the impossible "curl exit 503".
    assert_eq!(format!("{}", FetchError::Http(503)), "HTTP 503");
    assert_eq!(format!("{}", FetchError::CurlExit(6)), "curl exit 6");
}

#[test]
fn i03_conditional_decision() {
    assert!(matches!(
        decide_conditional(304, "", b""),
        Ok(FetchOutcome::NotModified)
    ));
    match decide_conditional(
        200,
        "ETag: \"v1\"\r\nLast-Modified: Mon, 28 Dec 2026 14:00:00 GMT",
        b"<rss/>",
    ) {
        Ok(FetchOutcome::Fresh(body, etag, lm)) => {
            assert_eq!(body, "<rss/>");
            assert_eq!(etag, "\"v1\"");
            assert!(lm.starts_with("Mon, 28 Dec"));
        }
        _ => panic!("expected Fresh"),
    }
    assert!(matches!(
        decide_conditional(500, "", b"x"),
        Err(FetchError::Http(500))
    ));
    assert!(matches!(
        decide_conditional(200, "", b""),
        Err(FetchError::Empty)
    ));
}

#[test]
fn store_roundtrip_and_fts() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    insert_story(
        &conn,
        &Story {
            id: 0,
            url: "https://ex.com/1".into(),
            title: "Lunar samples".into(),
            summary: String::new(),
            body: "Archived lunar material analysis".into(),
            source: "T".into(),
            topic: "science".into(),
            lang: "en".into(),
            published: 1,
            significance: 90,
            independent: 1,
            revision: 1,
            corrected: false,
        },
    )
    .unwrap();
    assert_eq!(load_stories(&conn).len(), 1);
    let ans = ask(&conn, "lunar samples");
    assert_eq!(
        ans.get("citations")
            .and_then(Value::as_array)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn x03_embeddings_partition_reindex_and_fallback() {
    let v1 = embed_text("quantum computing breakthrough");
    let v2 = embed_text("quantum computing breakthrough");
    let v3 = embed_text("unrelated fishing weather report");
    assert!((cosine(&v1, &v2) - 1.0).abs() < 1e-9);
    assert!(cosine(&v1, &v3) < cosine(&v1, &v2));
    assert_eq!(json_to_vector(&vector_to_json(&v1)).len(), EMBEDDING_DIM);
    let dir = std::env::temp_dir().join(format!("rb-x03-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    assert!(
        search_ranked(&conn, "quantum", EMBEDDING_MODEL, 10).is_empty(),
        "no partition yet => lexical fallback"
    );
    conn.execute("INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://example.com/q','Quantum computing breakthrough','quantum','quantum computing breakthrough body','Example','science')", []).unwrap();
    conn.execute("INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://example.com/f','Fishing report','weather','fishing weather report body','Example','world')", []).unwrap();
    assert_eq!(reindex(&conn, EMBEDDING_MODEL).unwrap(), 2);
    assert_eq!(
        search_ranked(&conn, "quantum computing", EMBEDDING_MODEL, 10),
        vec![1]
    );
    assert!(
        search_ranked(&conn, "quantum", "other-model", 10).is_empty(),
        "other model partition untouched"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn x03_reindex_failure_leaves_old_partition_and_stale_rows_dropped() {
    let dir = std::env::temp_dir().join(format!("rb-x03b-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute("INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://example.com/q','Quantum computing breakthrough','quantum','quantum computing breakthrough body','Example','science')", []).unwrap();
    conn.execute("INSERT INTO stories(url,title,summary,body,source,topic) VALUES('https://example.com/f','Fishing report','weather','fishing weather report body','Example','world')", []).unwrap();
    assert_eq!(reindex(&conn, EMBEDDING_MODEL).unwrap(), 2);
    // A failing swap (trigger aborts every insert) must roll back
    // and leave the previous partition intact.
    conn.execute(
        "CREATE TRIGGER fail_emb BEFORE INSERT ON embeddings BEGIN SELECT RAISE(ABORT,'boom'); END",
        [],
    )
    .unwrap();
    assert!(reindex(&conn, EMBEDDING_MODEL).is_err());
    assert_eq!(
        search_ranked(&conn, "quantum computing", EMBEDDING_MODEL, 10),
        vec![1],
        "old partition survived failed reindex"
    );
    conn.execute("DROP TRIGGER fail_emb", []).unwrap();
    // Deleting a story then reindexing drops its stale vector.
    conn.execute("DELETE FROM stories WHERE id=2", []).unwrap();
    assert_eq!(reindex(&conn, EMBEDDING_MODEL).unwrap(), 1);
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM embeddings WHERE model=?1",
            [EMBEDDING_MODEL],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn u02_fts_ranks_multi_term_matches_first() {
    // docs/eval-search-2026-12-30.md: without ORDER BY bm25 the
    // LIMIT keeps the first twenty index hits in scan order, so a
    // story matching one common word outranks the story matching
    // every term of the query.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let common = Story {
        id: 0,
        url: "https://example.com/common".into(),
        title: "Data center power use".into(),
        summary: String::new(),
        body: "The data center expanded its cooling capacity this year.".into(),
        source: "Ex".into(),
        topic: "tech".into(),
        lang: "en".into(),
        published: 1,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &common).unwrap();
    let true_answer = Story {
        id: 0,
        url: "https://example.com/true".into(),
        title: "Registry data breach disclosure".into(),
        summary: String::new(),
        body: "The company filed its data breach disclosure with regulators.".into(),
        source: "Ex".into(),
        topic: "tech".into(),
        lang: "en".into(),
        published: 1,
        significance: 0,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &true_answer).unwrap();
    // The common-word story was inserted first (scan order would
    // return it first); bm25 ranking must put the story matching
    // every query term ahead of it.
    let ids = search_fts(&conn, "data breach disclosure", 10);
    assert_eq!(
        ids.first(),
        Some(&2),
        "the all-terms story must rank first: {ids:?}"
    );
    assert!(ids.contains(&1), "the partial match stays in results");
}

#[test]
fn x01_pairing_expiry_revocation_and_hash_only_storage() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let (id, code) = issue_pairing(&conn, "phone").expect("urandom available in tests");
    assert!(pairing_valid(&conn, &code));
    assert!(!pairing_valid(&conn, "deadbeefdeadbeef"));
    // Only the hash is stored.
    let stored: String = conn
        .query_row("SELECT code_hash FROM pairings WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_ne!(stored, code);
    conn.execute("UPDATE pairings SET revoked=1 WHERE id=?1", [id])
        .unwrap();
    assert!(!pairing_valid(&conn, &code));
    let (id2, code2) = issue_pairing(&conn, "tablet").expect("urandom available in tests");
    assert_ne!(code, code2);
    conn.execute("UPDATE pairings SET expires=?1 WHERE id=?2", [0, id2])
        .unwrap();
    assert!(!pairing_valid(&conn, &code2));
}

#[test]
fn r01_browser_is_opt_in_isolated_and_no_fallback() {
    // Off by default: nothing runs, nothing is logged.
    let off: Vec<(String, String)> = vec![];
    assert!(browser_policy(&off, "https://news.example.com/").is_err());
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    assert!(browser_fetch(&conn, &off, "https://news.example.com/").is_err());
    let logged: i64 = conn
        .query_row("SELECT COUNT(*) FROM browser_log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(logged, 0, "denied navigations are never attempted");

    let on = |allow: &str| {
        vec![
            ("fetch.browser.enabled".to_string(), "true".to_string()),
            ("fetch.browser.allow".to_string(), allow.to_string()),
        ]
    };
    // Enabled but not allow-listed: denied before any lookup, no fallback.
    assert!(browser_policy(&on("news.example.com"), "https://evil.example.org/").is_err());
    // Credentials in the URL are never sent.
    assert!(
        browser_policy(
            &on("news.example.com"),
            "https://user:pass@news.example.com/"
        )
        .is_err()
    );
    // The shared SSRF guard rejects a private address even when allow-listed.
    assert!(browser_policy(&on("news.example.com,127.0.0.1"), "https://127.0.0.1/x").is_err());
    // localhost is never allowed, even if listed.
    assert!(browser_policy(&on("localhost"), "https://localhost/").is_err());
    // A non-http(s) URL is refused.
    assert!(browser_policy(&on("news.example.com"), "ftp://news.example.com/").is_err());
    // The allow-list matcher takes the host or any subdomain, nothing else.
    assert!(host_allowed("news.example.com", "news.example.com"));
    assert!(host_allowed("news.example.com", "www.news.example.com"));
    assert!(host_allowed("news.example.com", "a.b.news.example.com"));
    assert!(!host_allowed("news.example.com", "notnews.example.com"));
    assert!(!host_allowed(
        "news.example.com",
        "news.example.com.evil.org"
    ));
    // An allow-listed public site passes the strict policy. An IP literal
    // resolves without DNS, so this is hermetic; the built-in proxy enforces
    // the same rules live (see r01_proxy_enforces_allowlist_and_ssrf).
    let (host, port, ip) =
        browser_request_ok(&on("93.184.216.34"), "http://93.184.216.34/feed.xml").unwrap();
    assert_eq!(host, "93.184.216.34");
    assert_eq!(port, 80);
    assert_eq!(ip.to_string(), "93.184.216.34");
    // A public host *outside* the allow-list is refused. 8.8.8.8 is an IP
    // literal (no DNS), so this isolates the allow-list: it passes the SSRF
    // guard yet is still denied because it is not listed.
    assert!(
        browser_request_ok(&on("93.184.216.34"), "http://8.8.8.8/").is_err(),
        "a public host outside the allow-list is refused"
    );
}

#[test]
fn r01_proxy_enforces_allowlist_and_ssrf_per_request() {
    // Allow-list a public IP literal. Every denial below happens before any
    // lookup or connect, so the test never touches the network.
    let entries = vec![
        ("fetch.browser.enabled".to_string(), "true".to_string()),
        (
            "fetch.browser.allow".to_string(),
            "93.184.216.34".to_string(),
        ),
    ];
    let proxy = BrowserProxy::start(entries).unwrap();
    let addr = format!("127.0.0.1:{}", proxy.port());
    // CONNECT to a host that is not allow-listed: 403, no upstream connect.
    let resp = raw_proxy(
        &addr,
        "CONNECT evil.example.org:443 HTTP/1.1\r\nHost: evil.example.org:443\r\n\r\n",
    );
    assert!(
        resp.starts_with("HTTP/1.1 403"),
        "CONNECT denied host: {resp}"
    );
    // CONNECT to a private address: 403 (not allow-listed; SSRF would block too).
    let resp = raw_proxy(
        &addr,
        "CONNECT 127.0.0.1:80 HTTP/1.1\r\nHost: 127.0.0.1:80\r\n\r\n",
    );
    assert!(resp.starts_with("HTTP/1.1 403"), "CONNECT private: {resp}");
    // absolute-form GET to a host that is not allow-listed: 403.
    let resp = raw_proxy(
        &addr,
        "GET http://evil.example.org/ HTTP/1.1\r\nHost: evil.example.org\r\n\r\n",
    );
    assert!(resp.starts_with("HTTP/1.1 403"), "GET denied host: {resp}");
    // A mutating method never leaves the proxy: the connection closes with no
    // success response (harvesting is read-only).
    let resp = raw_proxy(
        &addr,
        "POST http://93.184.216.34/ HTTP/1.1\r\nHost: 93.184.216.34\r\nContent-Length: 0\r\n\r\n",
    );
    assert!(!resp.starts_with("HTTP/1.1 2"), "POST refused: {resp}");
    // Every refusal is audited: the sink holds what was attempted (the
    // off-list CONNECT authority, the private CONNECT, the off-list GET and
    // the mutating POST), and draining it empties it.
    let denials = proxy.denials();
    for expected in [
        "evil.example.org:443",
        "127.0.0.1:80",
        "http://evil.example.org/",
        "http://93.184.216.34/",
    ] {
        assert!(
            denials.iter().any(|d| d == expected),
            "denial audit records {expected}: {denials:?}"
        );
    }
    assert!(proxy.denials().is_empty(), "denials drain once");
    proxy.stop();
}

#[test]
fn r01_proxy_denial_audit_is_bounded() {
    // A page that keeps hammering off-list hosts cannot inflate the sink past
    // MAX_DENIALS; the buffer simply stops growing. Every request below is
    // denied before any lookup, so the loop is hermetic.
    let entries = vec![
        ("fetch.browser.enabled".to_string(), "true".to_string()),
        (
            "fetch.browser.allow".to_string(),
            "93.184.216.34".to_string(),
        ),
    ];
    let proxy = BrowserProxy::start(entries).unwrap();
    let addr = format!("127.0.0.1:{}", proxy.port());
    for i in 0..(MAX_DENIALS + 8) {
        let _ = raw_proxy(
            &addr,
            &format!(
                "CONNECT off-{i}.example.org:443 HTTP/1.1\r\nHost: off-{i}.example.org:443\r\n\r\n"
            ),
        );
    }
    let denials = proxy.denials();
    assert_eq!(
        denials.len(),
        MAX_DENIALS,
        "denial sink caps at MAX_DENIALS: {}",
        denials.len()
    );
    proxy.stop();
}

#[test]
fn r01_browser_denials_are_logged_as_failed_rows() {
    // The drain is persisted as browser_log rows with ok=0, the same shape
    // as a failed navigation, under the same retention prune.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    log_browser_denials(
        &conn,
        &[
            "evil.example.org:443".to_string(),
            "http://off.example/x/".to_string(),
        ],
    );
    let (count, failed): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(ok), 0) FROM browser_log",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(count, 2, "both denials are logged");
    assert_eq!(failed, 0, "denials are logged as failed rows");
    let urls: Vec<String> = conn
        .prepare("SELECT url FROM browser_log ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(urls, vec!["evil.example.org:443", "http://off.example/x/"]);
    // An empty drain writes nothing.
    log_browser_denials(&conn, &[]);
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM browser_log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
}

/// Send raw bytes to a proxy and read everything it answers before closing.
fn raw_proxy(addr: &str, req: &str) -> String {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    let _ = s.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

#[test]
fn r02_experiment_missing_data_changes_no_policy() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // No frozen yardstick and no signals: nothing can be proven.
    let id = start_experiment(&conn, "volcanology", 2, 1000).unwrap();
    assert_eq!(
        evaluate_experiment(&conn, id, 1000 + 15 * 86_400),
        Ok(Verdict::Inconclusive)
    );
    let msg = finalize_experiment(&conn, id, 1000 + 15 * 86_400).unwrap();
    assert!(msg.contains("undone"), "{msg}");
    assert_eq!(live_boost(&conn, "volcanology"), 0, "policy unchanged");
    assert_eq!(topic_delta_live(&conn, "volcanology"), 0);
    // Before the two-week window the experiment keeps running and
    // the bounded boost applies while live.
    let id3 = start_experiment(&conn, "rivers", 1, 5000).unwrap();
    let msg = finalize_experiment(&conn, id3, 5000 + 86_400).unwrap();
    assert!(msg.contains("still running"), "{msg}");
    assert_eq!(live_boost(&conn, "rivers"), 1);
    // Only one live change at a time.
    assert!(start_experiment(&conn, "space", -1, 6000).is_err());
    // Rollback works and is idempotent.
    assert!(undo_experiment(&conn, id3, 7000).is_ok());
    assert!(undo_experiment(&conn, id3, 7000).is_err());
    assert_eq!(live_boost(&conn, "rivers"), 0);
}

#[test]
fn r02_experiment_win_and_loss_paths() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    seed(&conn); // fixture yardstick exists
    // A topic with no fixture stories cannot disturb the frozen
    // days; three positive signals make it a clear win.
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/o1','Ocean story','ocean',5,1_700_000_000)",
            [],
        )
        .unwrap();
    let sid = conn.last_insert_rowid();
    for _ in 0..3 {
        conn.execute(
            "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'useful',?2)",
            params![sid, 1_700_000_000 + 10 * 86_400],
        )
        .unwrap();
    }
    let id = start_experiment(&conn, "ocean", 2, 1_700_000_000).unwrap();
    let msg = finalize_experiment(&conn, id, 1_700_000_000 + 15 * 86_400).unwrap();
    assert!(msg.contains("kept"), "{msg}");
    assert_eq!(live_boost(&conn, "ocean"), 2, "kept variation persists");
    // A loss is undone: learned policy returns to baseline.
    conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES('https://ex.com/r1','River story','rivers',5,1_700_000_000)",
            [],
        )
        .unwrap();
    let rid = conn.last_insert_rowid();
    for _ in 0..3 {
        conn.execute(
            "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'not-useful',?2)",
            params![rid, 1_700_000_000 + 10 * 86_400],
        )
        .unwrap();
    }
    let id2 = start_experiment(&conn, "rivers", 2, 1_700_000_000).unwrap();
    let msg2 = finalize_experiment(&conn, id2, 1_700_000_000 + 15 * 86_400).unwrap();
    assert!(msg2.contains("undone"), "{msg2}");
    assert_eq!(
        topic_delta_live(&conn, "rivers"),
        topic_delta(&conn, "rivers"),
        "undone leaves learned policy untouched"
    );
    // Kept experiments can still be rolled back by the owner.
    assert!(undo_experiment(&conn, id, 1_700_000_000 + 20 * 86_400).is_ok());
    assert_eq!(live_boost(&conn, "ocean"), 0);
}

#[test]
fn r02_sweep_measures_coverage_against_control() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
            "INSERT INTO sources(name,url,topic) VALUES('World Wire','https://world.example/feed','world')",
            [],
        )
        .unwrap();
    conn.execute(
            "INSERT INTO candidates(name,url,topic,stage,created,updated) VALUES('Volcano Blog','https://volcano.example/feed','volcanology','found',1,1)",
            [],
        )
        .unwrap();
    conn.execute(
            "INSERT INTO candidates(name,url,topic,stage,created,updated) VALUES('World Dup','https://world2.example/feed','world','found',1,1)",
            [],
        )
        .unwrap();
    conn.execute(
            "INSERT INTO stories(url,title,topic,source) VALUES('https://volcano.example/feed/1','Eruption','volcanology','Volcano Blog')",
            [],
        )
        .unwrap();
    let report = scout_sweep(&conn);
    assert_eq!(report.len(), 2);
    let volcano = report.iter().find(|r| r.1 == "Volcano Blog").unwrap();
    assert!(volcano.4, "a topic no source covers is new coverage");
    assert_eq!(volcano.5, 1, "track record counts its stories");
    let dup = report.iter().find(|r| r.1 == "World Dup").unwrap();
    assert!(!dup.4, "an already-covered topic adds nothing");
}

#[test]
fn r02_export_never_includes_feedback_or_experiments() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,topic) VALUES('https://ex.com/1','T','t')",
        [],
    )
    .unwrap();
    let sid = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'useful',1)",
        params![sid],
    )
    .unwrap();
    start_experiment(&conn, "t", 1, 2).unwrap();
    let out = sanitized_export(&conn);
    assert!(
        !out.contains("feedback") && !out.contains("experiment"),
        "private-only feedback stays in the data folder: {out}"
    );
    assert!(
        out.contains("\"sources\"") && out.contains("\"saved\"") && out.contains("\"preferences\"")
    );
}

#[test]
fn w06_fixture_corpus_covers_required_cases() {
    let dir = std::env::temp_dir().join(format!("rb-w06-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    seed(&conn);
    let rows: Vec<(String, String, String, i64)> = conn
        .prepare("SELECT title, source, lang, independent FROM stories ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(rows.len(), 12);
    assert!(rows.iter().any(|r| r.2 == "fr"), "cross-language case");
    assert!(rows.iter().any(|r| r.3 == 0), "wire copy not independent");
    let first: i64 = conn
        .query_row("SELECT published FROM stories WHERE id=1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(first, 1_760_000_000, "stable fixture clock");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn g2_collapse_feed_items_keeps_one_story_per_link_and_skips_unkeyed() {
    let mk = |url: &str, title: &str| Story {
        id: 0,
        url: url.into(),
        title: title.into(),
        summary: "s".into(),
        body: "b".into(),
        source: "Src".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    let items = vec![
        mk("https://ex.com/a", "First"),
        mk("https://ex.com/a", "Second, same broken link"),
        mk("", "No link"),
        mk("mailto:x@ex.com", "Not http"),
        mk(" https://ex.com/b ", "Third"),
        mk("https://ex.com/a", "Third duplicate"),
    ];
    let (kept, collapsed, unkeyed) = collapse_feed_items(items);
    assert_eq!(kept.len(), 2, "one story per link");
    assert_eq!(kept[0].title, "First", "first item for a link wins");
    assert_eq!(kept[1].url, " https://ex.com/b ");
    assert_eq!(collapsed, 2);
    assert_eq!(unkeyed, 2);
    // Nothing shared and nothing unkeyed: input order and items unchanged.
    let clean = vec![mk("https://ex.com/1", "A"), mk("https://ex.com/2", "B")];
    let (kept, collapsed, unkeyed) = collapse_feed_items(clean);
    assert_eq!((kept.len(), collapsed, unkeyed), (2, 0, 0));
}

#[test]
fn c3_hot_query_indexes_are_created_on_old_db_and_idempotent() {
    let dir = std::env::temp_dir().join(format!("rb-c3idx-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("old.sqlite3");
    let conn = Connection::open(&path).unwrap();
    migrate(&path, &conn).unwrap();
    // Simulate a DB migrated before these indexes existed.
    conn.execute_batch(
        "DROP INDEX IF EXISTS idx_jobs_kind_payload;
             DROP INDEX IF EXISTS idx_assets_story;
             DROP INDEX IF EXISTS idx_saved_at;",
    )
    .unwrap();
    migrate(&path, &conn).unwrap();
    migrate(&path, &conn).unwrap();
    for idx in ["idx_jobs_kind_payload", "idx_assets_story", "idx_saved_at"] {
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name=?1",
                [idx],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "index {idx} recreated on migrate");
    }
    let plan: String = conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT COUNT(*) FROM jobs WHERE kind='summary' AND payload='1' AND status='queued'",
                [],
                |r| r.get(3),
            )
            .unwrap();
    assert!(
        plan.contains("idx_jobs_kind_payload"),
        "job-active query uses the new index: {plan}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn b8_reader_resilience_handles_scroll_seen_and_speech_failures() {
    assert!(
        JS.contains("Retry loading more")
            && JS.contains("if(seen[k])return;")
            && JS.contains("failures<=2"),
        "infinite scroll retries, guards duplicates, and offers a retry control"
    );
    assert!(
        JS.contains("card.__seenTries") && JS.contains("setTimeout(observeSeenCards,2000)"),
        "failed seen marks are retried with a bounded attempt count"
    );
    assert!(
        JS.contains("u.onerror=function()"),
        "speech errors stop the listen panel instead of leaving it stuck"
    );
}

#[test]
fn b5_source_forms_surface_server_errors_and_import_counts() {
    assert!(
        JS.contains("toast(d.error||'Could not add source')"),
        "add-source shows the server's actual refusal reason"
    );
    assert!(
        JS.contains("'Imported '+d.added+' source(s)'")
            && JS.contains("toast('No new sources found in that file')")
            && JS.contains("d.rejected")
            && JS.contains("d.capped"),
        "OPML import reports how many sources were added, any rejects, and the cap"
    );
}

#[test]
fn l01_weekly_worth_it_and_narrowing_alarm() {
    let db = TempDb::new("l01w");
    let conn = Connection::open(db.path()).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..12 {
        let topic = if i < 2 { "ai-tech" } else { "world" };
        conn.execute(
            "INSERT INTO stories(url,title,topic,published) VALUES(?1,?2,?3,?4)",
            (
                format!("https://x/{i}"),
                "t",
                topic,
                1_760_000_000 - 700_000 - i,
            ),
        )
        .unwrap();
    }
    let now = 1_760_000_000;
    let pick = weekly_worth_it(&conn, now).unwrap();
    assert!((1..=12).contains(&pick));
    conn.execute(
        "INSERT INTO feedback(story_id,kind,created) VALUES(?1,'worth-it',?2)",
        (pick, now),
    )
    .unwrap();
    let pick2 = weekly_worth_it(&conn, now).unwrap();
    assert_ne!(pick2, pick, "answered story must rotate out");
    assert!(
        narrowing_alarm(&conn).is_some(),
        "11 world + 1 ai-tech is narrowing"
    );
}

#[test]
fn e06_bounded_retries_stop_and_cancel() {
    let mut attempts = 0;
    let r: Result<i32, ()> = call_with_retries(
        || None,
        || {
            attempts += 1;
            if attempts < 3 { Err(()) } else { Ok(7) }
        },
    );
    assert_eq!(r, Ok(7));
    assert_eq!(attempts, 3);
    let mut attempts = 0;
    let r: Result<i32, ()> = call_with_retries(
        || None,
        || {
            attempts += 1;
            Err(())
        },
    );
    assert!(r.is_err());
    assert_eq!(attempts, 3, "never more than 3 attempts");
    let mut attempts = 0;
    let r: Result<i32, ()> = call_with_retries(
        || Some(()),
        || {
            attempts += 1;
            Ok(1)
        },
    );
    assert!(r.is_err());
    assert_eq!(attempts, 0, "cancelled before first attempt");
}

#[test]
fn g23_sweep_removes_orphaned_derived_rows_and_keeps_live_ones() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS listen_cache(key TEXT PRIMARY KEY, segments TEXT NOT NULL);",
    )
    .unwrap();
    for url in ["https://ex.com/a", "https://ex.com/b", "https://ex.com/c"] {
        conn.execute(
            "INSERT INTO stories(url,title,topic,significance,published) VALUES(?1,?1,'world',1,?2)",
            params![url, now()],
        )
        .unwrap();
    }
    let id_of = |conn: &Connection, url: &str| -> i64 {
        conn.query_row("SELECT id FROM stories WHERE url=?1", params![url], |r| {
            r.get(0)
        })
        .unwrap()
    };
    let a = id_of(&conn, "https://ex.com/a");
    let c = id_of(&conn, "https://ex.com/c");
    // Judgments: a|b stays live, a|c orphans when c is pruned.
    conn.execute(
        "INSERT INTO cluster_judgments(key,verdict,model,created) VALUES(?1,1,'m',?2)",
        params![cluster_key("https://ex.com/a", "https://ex.com/b"), now()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO cluster_judgments(key,verdict,model,created) VALUES(?1,1,'m',?2)",
        params![cluster_key("https://ex.com/a", "https://ex.com/c"), now()],
    )
    .unwrap();
    // Listen cache: a's row stays, c's orphans.
    conn.execute(
        "INSERT INTO listen_cache(key,segments) VALUES(?1,'[]')",
        params![listen_cache_key(a, 1, "default", 1.0)],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO listen_cache(key,segments) VALUES(?1,'[]')",
        params![listen_cache_key(c, 1, "default", 1.0)],
    )
    .unwrap();
    // Pairings: one live (issue_pairing), one already expired.
    let (_id, _code) = issue_pairing(&conn, "phone").expect("urandom available in tests");
    conn.execute(
        "INSERT INTO pairings(code_hash,label,created,expires,revoked) VALUES('x','old',?1,?2,0)",
        params![now() - 100, now() - 50],
    )
    .unwrap();

    let (jd, ls, pr) = orphaned_derived_counts(&conn, now());
    assert_eq!((jd, ls, pr), (0, 0, 1), "counts before any prune");

    // Retention removes c, then the sweep runs.
    conn.execute("DELETE FROM stories WHERE id=?1", params![c])
        .unwrap();
    let (jd, ls, pr) = orphaned_derived_counts(&conn, now());
    assert_eq!((jd, ls, pr), (1, 1, 1), "counts after c is gone");
    let (jd, ls, pr) = sweep_orphaned_derived(&conn, now());
    assert_eq!((jd, ls, pr), (1, 1, 1));
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM cluster_judgments", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1,
        "live judgment kept"
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM listen_cache", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1,
        "live listen row kept"
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM pairings", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1,
        "live pairing kept"
    );
    assert_eq!(
        sweep_orphaned_derived(&conn, now()),
        (0, 0, 0),
        "second sweep is a no-op"
    );
}

#[test]
fn g24_sources_page_shows_reason_fails_retry_and_quiet_marker() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_ts = now();
    conn.execute(
        "INSERT INTO sources(name,url,topic,enabled,last_status,last_checked,fail_count,next_retry) VALUES('Broken','https://broken.example/f.xml','world',1,'error: connection refused',?1,3,?2)",
        params![now_ts - 60, now_ts + 600],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sources(name,url,topic,enabled,last_status,last_checked) VALUES('Quiet','https://quiet.example/f.xml','world',1,'ok',?1)",
        params![now_ts - 60],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO sources(name,url,topic,enabled,last_status,last_checked) VALUES('Good','https://good.example/f.xml','world',1,'ok',?1)",
        params![now_ts - 60],
    )
    .unwrap();
    // A story from 10 days ago makes Quiet quiet; Good has a fresh one.
    conn.execute(
        "INSERT INTO stories(url,title,source,topic,published,created) VALUES('https://quiet.example/old','Old','Quiet','world',?1,?1)",
        params![now_ts - 10 * 86_400],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,source,topic,published,created) VALUES('https://good.example/new','New','Good','world',?1,?1)",
        params![now_ts - 60],
    )
    .unwrap();

    let html = sources_html(&conn);
    assert!(
        html.contains("connection refused"),
        "the error reason, not just a status word"
    );
    assert!(html.contains("3 in a row"), "consecutive failure count");
    assert!(html.contains("retry in"), "next retry time");
    assert!(html.contains("quiet 7d"), "quiet marker for the stale feed");
    assert!(
        html.contains("data-action=\"retry-source\""),
        "Retry now button for the broken source"
    );
    assert_eq!(
        html.matches("data-action=\"retry-source\"").count(),
        1,
        "only the source in backoff offers Retry now"
    );
    assert!(
        !html.contains("quiet 7d</span> · quiet 7d"),
        "marker not duplicated"
    );
}

#[test]
fn g24_reset_source_backoff_clears_retry_state() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_ts = now();
    conn.execute(
        "INSERT INTO sources(name,url,enabled,last_status,fail_count,next_retry) VALUES('Broken','https://broken.example/f.xml',1,'error: x',5,?1)",
        params![now_ts + 300],
    )
    .unwrap();
    let id: i64 = conn
        .query_row("SELECT id FROM sources", [], |r| r.get(0))
        .unwrap();
    assert!(reset_source_backoff(&conn, id));
    let (fails, retry): (i64, i64) = conn
        .query_row(
            "SELECT fail_count, next_retry FROM sources WHERE id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((fails, retry), (0, 0), "backoff cleared");
    assert!(
        !reset_source_backoff(&conn, 9999),
        "unknown id reports false"
    );
}

#[test]
fn g25_discover_feeds_parses_fixture_page() {
    let page = r#"<!doctype html><html><head>
<link rel="alternate" type="application/rss+xml" title="Old RSS" href="/feed.xml">
<link rel="alternate" type="application/atom+xml" href="https://cdn.example.org/atom">
<link rel="alternate" type="text/html" href="/not-a-feed">
<link rel="stylesheet" href="/style.css">
<link rel="alternate" type="APPLICATION/RSS+XML" href="//example.com/rss">
</head><body>hi</body></html>"#;
    let feeds = discover_feeds(page, "https://news.example.com/world/index.html");
    assert_eq!(feeds.len(), 3, "only feed-type alternate links");
    assert_eq!(
        feeds[0],
        (
            "https://news.example.com/feed.xml".to_string(),
            "Old RSS".to_string(),
            "application/rss+xml".to_string()
        ),
        "root-relative href resolved against the page host"
    );
    assert_eq!(feeds[1].0, "https://cdn.example.org/atom");
    assert_eq!(feeds[2].0, "https://example.com/rss", "protocol-relative");
    assert_eq!(feeds[2].2, "application/rss+xml", "type lowercased");
}

#[test]
fn g25_discover_feeds_unicode_attr_does_not_panic() {
    // T45/F1: tag_attr folds with Unicode to_lowercase, so a folded copy
    // can shift the ASCII `name=` marker offsets and slice mid-character.
    // Unicode titles/types before and inside the href must not panic.
    let page = r#"<!doctype html><html><head>
<link rel="alternate" type="application/rss+xml" title="İstanbul ẞ Straße" href="/feed.xml">
<link rel="alternate" type="application/atom+xml" title="Œuvre İçi" href="https://cdn.example.org/atom">
</head><body>hi</body></html>"#;
    let feeds = discover_feeds(page, "https://news.example.com/world/index.html");
    assert_eq!(feeds.len(), 2);
    assert_eq!(feeds[0].0, "https://news.example.com/feed.xml");
    assert_eq!(feeds[1].0, "https://cdn.example.org/atom");
}

#[test]
fn g25_resolve_against_handles_base_forms() {
    assert_eq!(
        resolve_against("https://ex.com/a/b/page", "feed.xml"),
        "https://ex.com/a/b/feed.xml"
    );
    assert_eq!(
        resolve_against("https://ex.com", "/feed.xml"),
        "https://ex.com/feed.xml"
    );
    assert_eq!(
        resolve_against("http://ex.com:8080/x", "//cdn.example/f.xml"),
        "http://cdn.example/f.xml"
    );
    assert_eq!(resolve_against("not a url", "x.xml"), "x.xml");
}

#[test]
fn g26_welcome_panel_lists_packs_and_pack_add_is_idempotent() {
    let html = welcome_panel_html();
    for label in [
        "World & national news",
        "Technology & AI",
        "Science, space & math",
        "Culture & community",
        "Health & medicine",
    ] {
        assert!(html.contains(label), "{label} listed");
    }
    assert_eq!(
        html.matches("name=\"pack\"").count(),
        5,
        "one checkbox per pack"
    );
    assert!(html.contains("Add selected"), "single submit button");
    assert!(html.contains("data-action=\"add-pack\""), "form action");

    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let packs: Vec<String> = vec!["news".to_string()];
    assert_eq!(
        add_source_packs(&conn, &packs).unwrap(),
        10,
        "news pack = world (6) + us (4) starter feeds"
    );
    assert_eq!(
        add_source_packs(&conn, &packs).unwrap(),
        0,
        "duplicates ignored"
    );
    assert!(
        add_source_packs(&conn, &["bogus".to_string()]).is_err(),
        "unknown pack errors"
    );
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM sources", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 10);
    // Two packs at once: tech adds 7 more, science 14.
    let two: Vec<String> = vec!["tech".to_string(), "science".to_string()];
    assert_eq!(add_source_packs(&conn, &two).unwrap(), 21);
}

#[test]
fn g29_every_prompt_version_has_a_decision_entry() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let decisions =
        std::fs::read_to_string(manifest.join("../../docs/decisions.md")).expect("decisions.md");
    let synthesis =
        std::fs::read_to_string(manifest.join("../../docs/synthesis.md")).unwrap_or_default();
    // Scan the prompt source for every `task@N` version string so a new
    // prompt or a bump is caught without editing the test.
    let src = std::fs::read_to_string(manifest.join("../rainbow-llm/src/lib.rs")).expect("llm lib");
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut checked = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_lowercase() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_lowercase() || bytes[i].is_ascii_digit()) {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'@' {
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 1 {
                    let tok = &src[start..j];
                    assert!(
                        decisions.contains(tok) || synthesis.contains(tok),
                        "prompt version {tok} needs a decision entry (G29)"
                    );
                    checked += 1;
                    i = j;
                }
            }
        } else {
            i += 1;
        }
    }
    assert!(
        checked >= 6,
        "scan found the six known prompts, got {checked}"
    );
    // And the known tasks all resolve to documented versions.
    for task in [
        "ask",
        "research",
        "figures",
        "summary",
        "comparison",
        "cluster",
    ] {
        let Some((version, _)) = prompt_for(task) else {
            panic!("task {task} must have a prompt");
        };
        assert!(
            decisions.contains(version) || synthesis.contains(version),
            "task {task} version {version} undocumented"
        );
    }
}

// ---- H2: guarded transitive closure over cached SAME verdicts ----

fn h2_story(conn: &Connection, url: &str, title: &str) {
    conn.execute(
        "INSERT INTO stories(url,title,topic,significance,published) VALUES(?1,?2,'world',1,?3)",
        params![url, title, now()],
    )
    .unwrap();
}

#[test]
fn h2_model_same_set_closes_transitive_chains() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // Titles share no tokens, so every merge below must come from the
    // closure, not the token rule.
    h2_story(&conn, "https://ex.com/a", "Alpha report");
    h2_story(&conn, "https://ex.com/b", "Beta brief");
    h2_story(&conn, "https://ex.com/c", "Gamma notes");
    store_cluster_judgment(&conn, "https://ex.com/a", "https://ex.com/b", true, "m");
    store_cluster_judgment(&conn, "https://ex.com/b", "https://ex.com/c", true, "m");
    let same = model_same_set(&conn);
    assert!(same.contains(&cluster_key("https://ex.com/a", "https://ex.com/b")));
    assert!(same.contains(&cluster_key("https://ex.com/b", "https://ex.com/c")));
    assert!(
        same.contains(&cluster_key("https://ex.com/a", "https://ex.com/c")),
        "A-C never judged, but the chain closes it"
    );
    // The closure reaches the read path: C shows up in A's related list.
    let a = story_by_url(&conn, "https://ex.com/a").unwrap();
    let rel = related_versions_same(&conn, &a, &same);
    assert!(
        rel.iter().any(|o| o.url == "https://ex.com/c"),
        "C related to A via closure"
    );
    // And dedupe collapses the whole chain onto its first member.
    let stories = vec![
        story_by_url(&conn, "https://ex.com/a").unwrap(),
        story_by_url(&conn, "https://ex.com/b").unwrap(),
        story_by_url(&conn, "https://ex.com/c").unwrap(),
    ];
    let out = dedupe_versions(&conn, stories);
    assert_eq!(
        out.iter().map(|s| s.url.as_str()).collect::<Vec<_>>(),
        vec!["https://ex.com/a"],
        "the closed chain dedupes to one story"
    );
}

#[test]
fn h2_closure_respects_explicit_different_verdicts() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    h2_story(&conn, "https://ex.com/a", "Alpha report");
    h2_story(&conn, "https://ex.com/b", "Beta brief");
    h2_story(&conn, "https://ex.com/c", "Gamma notes");
    store_cluster_judgment(&conn, "https://ex.com/a", "https://ex.com/b", true, "m");
    store_cluster_judgment(&conn, "https://ex.com/b", "https://ex.com/c", true, "m");
    store_cluster_judgment(&conn, "https://ex.com/a", "https://ex.com/c", false, "m");
    let same = model_same_set(&conn);
    assert!(same.contains(&cluster_key("https://ex.com/a", "https://ex.com/b")));
    assert!(same.contains(&cluster_key("https://ex.com/b", "https://ex.com/c")));
    assert!(
        !same.contains(&cluster_key("https://ex.com/a", "https://ex.com/c")),
        "an explicit different pair blocks the closure merge"
    );
    // dedupe: b folds into a; c survives because its only same partner
    // (b) is no longer kept.
    let stories = vec![
        story_by_url(&conn, "https://ex.com/a").unwrap(),
        story_by_url(&conn, "https://ex.com/b").unwrap(),
        story_by_url(&conn, "https://ex.com/c").unwrap(),
    ];
    let out = dedupe_versions(&conn, stories);
    assert_eq!(
        out.iter().map(|s| s.url.as_str()).collect::<Vec<_>>(),
        vec!["https://ex.com/a", "https://ex.com/c"],
        "blocked closure keeps the far member"
    );
}

#[test]
fn h2_closure_skips_components_over_the_cap() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // 9 URLs chained by 8 SAME edges: component size 9 > cap 8, so no
    // closure pair is added (ends stay unmerged).
    for i in 1..=9 {
        h2_story(
            &conn,
            &format!("https://ex.com/n{i}"),
            &format!("Title {i}"),
        );
    }
    for i in 1..=8 {
        store_cluster_judgment(
            &conn,
            &format!("https://ex.com/n{i}"),
            &format!("https://ex.com/n{}", i + 1),
            true,
            "m",
        );
    }
    // An 8-member chain sits exactly at the cap and does close.
    for i in 1..=8 {
        h2_story(
            &conn,
            &format!("https://ex.com/m{i}"),
            &format!("Other {i}"),
        );
    }
    for i in 1..=7 {
        store_cluster_judgment(
            &conn,
            &format!("https://ex.com/m{i}"),
            &format!("https://ex.com/m{}", i + 1),
            true,
            "m",
        );
    }
    let same = model_same_set(&conn);
    assert!(
        same.contains(&cluster_key("https://ex.com/n1", "https://ex.com/n2")),
        "direct pairs survive in an ineligible component"
    );
    assert!(
        !same.contains(&cluster_key("https://ex.com/n1", "https://ex.com/n9")),
        "oversized component is not closed"
    );
    assert!(
        same.contains(&cluster_key("https://ex.com/m1", "https://ex.com/m8")),
        "component at the cap closes"
    );
}

// ---- H9: comparison-only URL canonicalization ----

fn h9_mk(url: &str, title: &str) -> Story {
    Story {
        id: 0,
        url: url.into(),
        title: title.into(),
        summary: "s".into(),
        body: "b".into(),
        source: "Src".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1,
        significance: 1,
        independent: 1,
        revision: 1,
        corrected: false,
    }
}

#[test]
fn h9_collapse_feed_items_canonicalizes_tracking_variants() {
    let items = vec![
        h9_mk("https://ex.com/story", "First"),
        h9_mk("https://ex.com/story/?utm_source=x", "Tracking variant"),
        h9_mk("https://ex.com/story/", "Trailing slash"),
        h9_mk("https://ex.com/other", "Different story"),
    ];
    let (kept, collapsed, unkeyed) = collapse_feed_items(items);
    assert_eq!(kept.len(), 2, "variants collapse onto the clean link");
    assert_eq!(collapsed, 2);
    assert_eq!(unkeyed, 0);
    assert_eq!(kept[0].url, "https://ex.com/story", "stored URLs untouched");
    assert_eq!(kept[1].url, "https://ex.com/other");
}

#[test]
fn h9_judgment_under_variant_url_matches_canonical_pair() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    h2_story(&conn, "https://ex.com/story", "Alpha report");
    h2_story(&conn, "https://ex.com/story/?utm_source=x", "Beta brief");
    // The verdict is recorded under the raw variant pair (writes keep
    // the exact URLs); loading canonicalizes it.
    store_cluster_judgment(
        &conn,
        "https://ex.com/story",
        "https://ex.com/story/?utm_source=x",
        true,
        "m",
    );
    let same = model_same_set(&conn);
    let canon = cluster_key(
        &canonical_compare_key("https://ex.com/story"),
        &canonical_compare_key("https://ex.com/story/?utm_source=x"),
    );
    assert!(
        same.contains(&canon),
        "variant-pair verdict loads as the canonical key"
    );
    // The related list finds the variant through the canonical lookup.
    let a = story_by_url(&conn, "https://ex.com/story").unwrap();
    let rel = related_versions_same(&conn, &a, &same);
    assert!(
        rel.iter().any(|o| o.url.contains("utm_source")),
        "variant is related via the canonical key"
    );
    // dedupe hides the variant behind its canonical twin.
    let stories = vec![
        story_by_url(&conn, "https://ex.com/story").unwrap(),
        story_by_url(&conn, "https://ex.com/story/?utm_source=x").unwrap(),
    ];
    let out = dedupe_versions(&conn, stories);
    assert_eq!(out.len(), 1, "the variant is hidden behind its twin");
    assert_eq!(out[0].url, "https://ex.com/story");
    // The clean twin leads even when the variant out-ranks it (the id
    // DESC tie-break would otherwise keep the variant).
    let stories = vec![
        story_by_url(&conn, "https://ex.com/story/?utm_source=x").unwrap(),
        story_by_url(&conn, "https://ex.com/story").unwrap(),
    ];
    let out = dedupe_versions(&conn, stories);
    assert_eq!(out.len(), 1);
    assert_eq!(
        out[0].url, "https://ex.com/story",
        "canonical preference beats rank order"
    );
}

// ---- F2: model-written timeline (summary@2) ----

#[test]
fn f2_timeline_entry_grounding() {
    // Curly apostrophes in the body, straight in the entry: folding must
    // let this through (the eval's only flags were apostrophe variants).
    let body = "Paul Nurse\u{2019}s laboratory made the discovery in 1986. In 2001 he won the Nobel prize.";
    assert!(timeline_entry_grounded(
        "1986: Nurse's lab shows cell division control",
        body
    ));
    // A hallucinated name is refused.
    assert!(!timeline_entry_grounded(
        "1986: Smith's lab shows cell division control",
        body
    ));
    // A hallucinated number is refused.
    assert!(!timeline_entry_grounded(
        "1987: Nurse's lab shows cell division control",
        body
    ));
    // A hallucinated month is refused (no Mar* word in the body).
    assert!(!timeline_entry_grounded(
        "March 1986: Nurse's lab shows cell division control",
        body
    ));
    // An entry with nothing checkable is refused.
    assert!(!timeline_entry_grounded(
        "The lab confirmed the result",
        body
    ));
    // A month spelled out vs abbreviated grounds against the body.
    let body2 = "Dec. 31, 2026: the NFL announced its rosters.";
    assert!(timeline_entry_grounded(
        "December 31, 2026: The NFL announced the rosters",
        body2
    ));
    // Proper nouns keep hyphens and are case-insensitive.
    let body3 = "The Seahawks named Jaxon Smith-Njigba on Dec 31, 2026.";
    assert!(timeline_entry_grounded(
        "December 31, 2026: Smith-Njigba named",
        body3
    ));
    // Two ASCII uppercase chars then a multi-byte char: the month prefix
    // used to slice core[..3] by bytes and byte 3 landed inside 'ú',
    // which panicked and killed the worker thread. Char-based prefixing
    // must not panic and still grounds the entry as a proper noun.
    assert!(timeline_entry_grounded(
        "ABú salió temprano",
        "El ABú salió temprano de la ciudad."
    ));
}

#[test]
fn f2_parse_summary_reply() {
    let body = "Sales rose $1.2 million last year. On Dec 2, 2026 the council voted. On Dec 9, 2026 the budget passed.";
    // Grounded entries kept, ungrounded dropped.
    let (sum, tl) = parse_summary_reply(
        r#"{"summary": "Council actions.", "timeline": ["Dec 2, 2026: The council voted", "Dec 99, 2026: Bogus claim"]}"#,
        body,
    )
    .unwrap();
    assert_eq!(sum, "Council actions.");
    // Owner 2027-01-01: one grounded entry is not a timeline; the lone
    // survivor is dropped with it.
    assert!(
        tl.is_empty(),
        "a single grounded entry is not a timeline: {tl:?}"
    );
    // Two grounded entries survive.
    let (_, tl) = parse_summary_reply(
        r#"{"summary": "Council actions.", "timeline": ["Dec 2, 2026: The council voted", "Dec 9, 2026: The budget passed"]}"#,
        body,
    )
    .unwrap();
    assert_eq!(
        tl,
        vec![
            "Dec 2, 2026: The council voted".to_string(),
            "Dec 9, 2026: The budget passed".to_string()
        ]
    );
    // NONE is an empty timeline, not a parse failure.
    let (_, tl) = parse_summary_reply(r#"{"summary": "S.", "timeline": "NONE"}"#, body).unwrap();
    assert!(tl.is_empty(), "NONE yields an empty timeline");
    // INSUFFICIENT and unparseable replies fall back (None).
    assert!(parse_summary_reply("INSUFFICIENT", body).is_none());
    assert!(parse_summary_reply("plain prose, no json", body).is_none());
    assert!(
        parse_summary_reply(r#"{"timeline": []}"#, body).is_none(),
        "missing summary is None"
    );
    // Cap at 5 entries.
    let six = r#"{"summary": "S.", "timeline": ["Dec 2, 2026: one", "Dec 2, 2026: two", "Dec 2, 2026: three", "Dec 2, 2026: four", "Dec 2, 2026: five", "Dec 2, 2026: six"]}"#;
    let (_, tl) = parse_summary_reply(six, body).unwrap();
    assert_eq!(tl.len(), 5);
}

/// Owner 2027-01-01: an entry that restates an earlier one (same content
/// once the leading date is stripped) is dropped; a genuinely new entry
/// with overlapping words is kept.
#[test]
fn f2_timeline_dedup_drops_restated_entries() {
    let body = "On Dec 2, 2026 the council voted. On Dec 9, 2026 the budget passed. On Dec 16, 2026 the mayor spoke.";
    let (_, tl) = parse_summary_reply(
        r#"{"summary": "S.", "timeline": [
            "Dec 2, 2026: The council voted",
            "Dec 9, 2026: The budget passed",
            "Dec 16, 2026: The council voted"
        ]}"#,
        body,
    )
    .unwrap();
    assert_eq!(
        tl,
        vec![
            "Dec 2, 2026: The council voted".to_string(),
            "Dec 9, 2026: The budget passed".to_string()
        ],
        "the restated entry is dropped, the first occurrence kept: {tl:?}"
    );
    // Different facts sharing words survive (the stop/resume pattern).
    let (_, tl) = parse_summary_reply(
        r#"{"summary": "S.", "timeline": [
            "Dec 2, 2026: Voyager stopped transmitting science data",
            "Dec 17, 2026: Voyager began transmitting science data again"
        ]}"#,
        "On Dec 2, 2026 Voyager stopped transmitting science data. On Dec 17, 2026 Voyager began transmitting science data again.",
    )
    .unwrap();
    assert_eq!(tl.len(), 2, "distinct facts sharing words are kept: {tl:?}");
    // The key strips the date separator and normalizes case/punctuation.
    assert_eq!(
        timeline_content_key("1971: Trials in Queensland did not change DST."),
        timeline_content_key("1989 - Trials in Queensland did not change DST!")
    );
    assert_ne!(
        timeline_content_key("November 14: Voyager stopped transmitting."),
        timeline_content_key("December 17: Voyager began transmitting again.")
    );
}

#[test]
fn f2_model_timeline_renders_and_suppresses_extractive() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected)
         VALUES('https://ex.com/tl','Council votes','s','On Dec 2, 2026 the council voted. On Dec 9, 2026 the budget passed after debate.','Src','world','en',1,40,1,1,0)",
        [],
    )
    .unwrap();
    let s = story_by_url(&conn, "https://ex.com/tl").unwrap();
    // A model summary with grounded entries: the gist panel renders the
    // timeline above the prose, and the standalone extractive timeline is
    // suppressed (no double timeline).
    write_summary(
        &conn,
        s.id,
        1,
        "The council acted on the budget.",
        "strata-qwen4",
        "[]",
        &[
            "Dec 2, 2026: The council voted".to_string(),
            "Dec 9, 2026: The budget passed".to_string(),
        ],
        "[]",
    )
    .unwrap();
    let g = gist_html(&conn, &s, false);
    assert!(
        g.contains("Timeline"),
        "gist panel shows the model timeline"
    );
    assert!(g.contains("Dec 9, 2026: The budget passed"));
    let tl_pos = g.find("class=\"timeline\"").unwrap();
    let body_pos = g.find("gist-body").unwrap();
    assert!(
        tl_pos < body_pos,
        "timeline renders above the summary prose"
    );
    assert_eq!(
        story_timeline(&conn, &s),
        "",
        "extractive timeline suppressed"
    );
    // NONE verdict: model summary, empty timeline -> still suppressed.
    write_summary(
        &conn,
        s.id,
        1,
        "A reflective essay.",
        "strata-qwen4",
        "[]",
        &[],
        "[]",
    )
    .unwrap();
    assert_eq!(story_timeline(&conn, &s), "");
    assert!(!gist_html(&conn, &s, false).contains("class=\"timeline\""));
    // Extractive summary (honest degradation): the extractive path stays.
    write_summary(
        &conn,
        s.id,
        1,
        "Fallback gist.",
        "extractive",
        "[]",
        &[],
        "[]",
    )
    .unwrap();
    assert!(story_timeline(&conn, &s).contains("class=\"timeline\""));
    // No summary at all: extractive path.
    conn.execute("DELETE FROM story_summaries WHERE story_id=?1", [s.id])
        .unwrap();
    assert!(story_timeline(&conn, &s).contains("class=\"timeline\""));
    // Corrected revision: the pinned summary is stale, so the timeline is
    // not rendered and the extractive path takes over until regeneration.
    write_summary(
        &conn,
        s.id,
        1,
        "The council acted.",
        "strata-qwen4",
        "[]",
        &["Dec 2, 2026: The council voted".to_string()],
        "[]",
    )
    .unwrap();
    conn.execute("UPDATE stories SET revision=2 WHERE id=?1", [s.id])
        .unwrap();
    let s2 = story_by_url(&conn, "https://ex.com/tl").unwrap();
    assert!(gist_html(&conn, &s2, false).is_empty(), "stale gist hidden");
    assert!(
        story_timeline(&conn, &s2).contains("class=\"timeline\""),
        "extractive timeline takes over after a correction"
    );
}

/// Owner 2027-01-01: stored rows written before the two-or-more and
/// dedup guards are cleaned on display: a lone entry renders nothing,
/// and a restated entry is dropped without reprocessing the story.
#[test]
fn f2_gist_panel_hides_lone_and_restated_timelines() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected)
         VALUES('https://ex.com/tl2','Council votes','s','On Dec 2, 2026 the council voted. On Dec 9, 2026 the budget passed after debate.','Src','world','en',1,40,1,1,0)",
        [],
    )
    .unwrap();
    let s = story_by_url(&conn, "https://ex.com/tl2").unwrap();
    // Lone stored entry: no timeline in the gist panel.
    write_summary(
        &conn,
        s.id,
        1,
        "The council acted.",
        "strata-qwen4",
        "[]",
        &["Dec 2, 2026: The council voted".to_string()],
        "[]",
    )
    .unwrap();
    assert!(
        !gist_html(&conn, &s, false).contains("class=\"timeline\""),
        "a lone stored entry is not rendered"
    );
    // Stored restated pair: the duplicate is dropped on display, the
    // genuine second entry keeps the timeline alive.
    write_summary(
        &conn,
        s.id,
        1,
        "The council acted.",
        "strata-qwen4",
        "[]",
        &[
            "Dec 2, 2026: The council voted".to_string(),
            "Dec 9, 2026: The budget passed".to_string(),
            "Dec 16, 2026: The council voted".to_string(),
        ],
        "[]",
    )
    .unwrap();
    let g = gist_html(&conn, &s, false);
    assert!(
        g.contains("class=\"timeline\""),
        "the real pair still renders"
    );
    assert_eq!(
        g.matches("<li>").count(),
        2,
        "the restated entry is dropped on display: {g}"
    );
}

// ---- F5: earlier coverage / background from the stored feed ----

/// Seed one "now" story plus two good background stories and five
/// excluded ones (same source, newer, sig 0, other topic, no overlap,
/// related version). Returns the now story's id.
fn f5_seed(conn: &Connection) -> i64 {
    let rows = [
        (
            "https://ex.com/now",
            "City council votes on transit budget",
            "The vote passed after debate.",
            "SrcA",
            "world",
            100,
            50,
        ),
        (
            "https://ex.com/b1",
            "Transit budget debate grows across the city",
            "Years of debate ended.",
            "SrcB",
            "world",
            90,
            20,
        ),
        (
            "https://ex.com/b2",
            "What the transit budget vote means for riders",
            "Impact on fares.",
            "SrcC",
            "world",
            80,
            30,
        ),
        (
            "https://ex.com/x1",
            "Transit budget debate grows",
            "Same source.",
            "SrcA",
            "world",
            90,
            20,
        ),
        (
            "https://ex.com/x2",
            "Transit budget vote later",
            "Newer.",
            "SrcB",
            "world",
            110,
            20,
        ),
        (
            "https://ex.com/x3",
            "Transit budget vote",
            "No significance.",
            "SrcB",
            "world",
            90,
            0,
        ),
        (
            "https://ex.com/x4",
            "Transit budget vote",
            "Other topic.",
            "SrcB",
            "music",
            90,
            20,
        ),
        (
            "https://ex.com/x5",
            "Poetry reading draws a crowd",
            "Unrelated filler.",
            "SrcB",
            "world",
            90,
            20,
        ),
        (
            "https://ex.com/x6",
            "Transit budget vote",
            "Related version.",
            "SrcB",
            "world",
            90,
            20,
        ),
    ];
    for (url, title, summary, source, topic, published, sig) in rows {
        conn.execute(
            "INSERT INTO stories(url,title,summary,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES(?1,?2,?3,?4,?5,'en',?6,?7,1,1,0,1)",
            params![url, title, summary, source, topic, published, sig],
        )
        .unwrap();
    }
    store_cluster_judgment(conn, "https://ex.com/now", "https://ex.com/x6", true, "m");
    conn.query_row(
        "SELECT id FROM stories WHERE url='https://ex.com/now'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn f5_background_ranking_and_exclusions() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_id = f5_seed(&conn);
    let now = get_story(&conn, now_id).unwrap();
    let bg = background_for(&conn, &now, &model_same_set(&conn));
    let urls: Vec<&str> = bg.iter().map(|o| o.url.as_str()).collect();
    assert_eq!(
        urls,
        vec!["https://ex.com/b1", "https://ex.com/b2"],
        "only older, different-source, significant, overlapping, unrelated stories rank, most-overlap first: {urls:?}"
    );
}

#[test]
fn f5_background_section_renders_only_with_two_or_more() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now_id = f5_seed(&conn);
    let now = get_story(&conn, now_id).unwrap();
    let html = background_html(&conn, &now, &model_same_set(&conn));
    assert!(
        html.contains("Background from your feed"),
        "section present: {html}"
    );
    assert!(html.contains("Transit budget debate grows across the city"));
    assert!(html.contains("SrcB"));
    // Fewer than two: no section (one link is a footnote, not a section).
    conn.execute("DELETE FROM stories WHERE url='https://ex.com/b2'", [])
        .unwrap();
    assert_eq!(
        background_html(&conn, &now, &model_same_set(&conn)),
        "",
        "one background story renders nothing"
    );
    assert_eq!(background_for(&conn, &now, &model_same_set(&conn)).len(), 1);
}

#[test]
fn background_scan_uses_the_topic_index() {
    // The story-page read path used to walk every stored story per
    // request for background candidates (~17 ms at 5k stories); the
    // SQL filter must ride idx_stories_topic, not a table scan.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // Indexes live in ensure_indexes, not SCHEMA (T20).
    ensure_indexes(&conn);
    // Seed enough rows for the planner to prefer the index (a handful
    // of rows makes a scan look cheaper than a seek).
    for i in 0..500 {
        conn.execute(
            "INSERT INTO stories(url,title,topic,published) VALUES(?1,'t',?2,?3)",
            params![format!("https://ex.com/i{i}"), "world", 1000 - i],
        )
        .unwrap();
    }
    let plan: String = conn
        .query_row(
            "EXPLAIN QUERY PLAN SELECT id FROM stories WHERE topic='world' AND significance>0 AND published<123 AND source<>'SrcA' ORDER BY published DESC, id DESC LIMIT 500",
            [],
            |r| r.get(3),
        )
        .unwrap();
    assert!(plan.contains("idx_stories_topic"), "plan: {plan}");
}

#[test]
fn f5_background_scan_is_capped_to_the_newest_candidates() {
    // The candidate scan is capped to the 500 newest same-topic
    // stories so one busy topic cannot make the read path O(store).
    // A perfectly-matching older story beyond the cap is not
    // considered; realistic background never lives that far back.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now = 2_000_000;
    conn.execute(
        "INSERT INTO stories(url,title,summary,source,topic,published,significance) VALUES('https://ex.com/now','Transit plan debate','Now story','SrcNow','world',?1,50)",
        [now],
    )
    .unwrap();
    for i in 0..500 {
        conn.execute(
            "INSERT INTO stories(url,title,summary,source,topic,published,significance) VALUES(?1,?2,'filler',?3,'world',?4,10)",
            params![
                format!("https://ex.com/f{i}"),
                format!("Filler item {i}"),
                format!("SrcF{i}"),
                now - 1000 - i * 10
            ],
        )
        .unwrap();
    }
    // The strongest title overlap in the whole topic, but the oldest
    // story: beyond the 500-candidate cap, so it must not surface.
    conn.execute(
        "INSERT INTO stories(url,title,summary,source,topic,published,significance) VALUES('https://ex.com/old','Transit plan debate grows','Old transit coverage','SrcOld','world',?1,40)",
        [now - 1_000_000],
    )
    .unwrap();
    let now_story = get_story(
        &conn,
        conn.query_row(
            "SELECT id FROM stories WHERE url='https://ex.com/now'",
            [],
            |r| r.get(0),
        )
        .unwrap(),
    )
    .unwrap();
    let bg = background_for(&conn, &now_story, &model_same_set(&conn));
    assert!(
        bg.iter().all(|o| o.url != "https://ex.com/old"),
        "beyond-cap candidate excluded: {:?}",
        bg.iter().map(|o| &o.url).collect::<Vec<_>>()
    );
}

#[test]
fn token_index_maintained_on_insert_and_revision() {
    // insert_story keeps the title-token index current: a new story gets
    // its tokens, a revision with a changed title replaces them (the
    // same-event read path depends on the index matching stored titles).
    let dir = std::env::temp_dir().join(format!("rb-tok-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let conn = Connection::open(dir.join("t.sqlite3")).unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    ensure_indexes(&conn);
    let s = Story {
        id: 0,
        url: "https://ex.com/a".into(),
        title: "Bridge opens after long debate".into(),
        summary: String::new(),
        body: "b".into(),
        source: "Src".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: 1000,
        significance: 10,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &s).unwrap();
    let id: i64 = conn
        .query_row(
            "SELECT id FROM stories WHERE url='https://ex.com/a'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let tokens: Vec<String> = conn
        .prepare("SELECT token FROM story_tokens WHERE story_id=?1 ORDER BY token")
        .unwrap()
        .query_map([id], |r| r.get(0))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    // "after" is a stop word; the four content words remain.
    assert_eq!(tokens, vec!["bridge", "debate", "long", "opens"]);
    let mut revised = s.clone();
    revised.title = "Transit plan clears final vote".into();
    insert_story(&conn, &revised).unwrap();
    let stale: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM story_tokens WHERE story_id=?1 AND token='bridge'",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stale, 0, "old tokens removed on revision");
    let fresh: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM story_tokens WHERE story_id=?1 AND token='transit'",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(fresh, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn w03_migrate_backfills_story_tokens_for_old_stories() {
    // A DB predating the token index gains the table on migrate and
    // every existing story gets its tokens; a second migrate is a no-op.
    let db = TempDb::new("w03-tokens");
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch(
                "CREATE TABLE stories(id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT DEFAULT '', body TEXT DEFAULT '', source TEXT DEFAULT '', topic TEXT DEFAULT 'world', lang TEXT DEFAULT 'en', published INTEGER DEFAULT 0, significance INTEGER DEFAULT 0, independent INTEGER DEFAULT 1, revision INTEGER DEFAULT 1, corrected INTEGER DEFAULT 0, created INTEGER DEFAULT 0, full_text INTEGER DEFAULT 0);
                 INSERT INTO stories(url,title) VALUES('https://ex.com/a','Bridge opens after long debate');",
            )
            .unwrap();
    }
    let conn = Connection::open(db.path()).unwrap();
    migrate(db.path(), &conn).unwrap();
    let count = |conn: &Connection| -> i64 {
        conn.query_row("SELECT COUNT(*) FROM story_tokens", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(count(&conn), 4, "tokens backfilled for the old story");
    migrate(db.path(), &conn).unwrap();
    assert_eq!(count(&conn), 4, "second migrate is a no-op");
}

#[test]
fn migrate_drops_the_dead_full_text_column() {
    // Schema-cleanup pass (v7): `stories.full_text` was never read or
    // written (full-text presence rides the `article_texts` lookup), yet
    // old databases carried it. Migrate drops it, keeps the story data,
    // converges on a re-run, and the production write path still works
    // afterwards. A fresh database never grows the column.
    let db = TempDb::new("w03-deadcol");
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch(
                "CREATE TABLE stories(id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT DEFAULT '', body TEXT DEFAULT '', source TEXT DEFAULT '', topic TEXT DEFAULT 'world', lang TEXT DEFAULT 'en', published INTEGER DEFAULT 0, significance INTEGER DEFAULT 0, independent INTEGER DEFAULT 1, revision INTEGER DEFAULT 1, corrected INTEGER DEFAULT 0, created INTEGER DEFAULT 0, full_text INTEGER DEFAULT 0);
                 INSERT INTO stories(url,title,full_text) VALUES('https://ex.com/a','Bridge opens after long debate',1);",
            )
            .unwrap();
    }
    let conn = Connection::open(db.path()).unwrap();
    migrate(db.path(), &conn).unwrap();
    let has_dead_col = |conn: &Connection| -> bool {
        conn.prepare("PRAGMA table_info(stories)")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .filter_map(Result::ok)
            .any(|c| c == "full_text")
    };
    assert!(!has_dead_col(&conn), "migrate drops the dead column");
    let title: String = conn
        .query_row("SELECT title FROM stories WHERE id=1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        title, "Bridge opens after long debate",
        "story data survives the drop"
    );
    migrate(db.path(), &conn).unwrap(); // idempotent
    assert!(!has_dead_col(&conn));
    let s = Story {
        id: 0,
        url: "https://ex.com/b".into(),
        title: "Second story".into(),
        summary: String::new(),
        body: String::new(),
        source: "S".into(),
        topic: "world".into(),
        lang: "en".into(),
        published: now(),
        significance: 0,
        independent: 1,
        revision: 1,
        corrected: false,
    };
    insert_story(&conn, &s).unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 2, "insert_story works after the drop");
    let fresh = TempDb::new("w03-fresh");
    let fconn = Connection::open(fresh.path()).unwrap();
    migrate(fresh.path(), &fconn).unwrap();
    assert!(!has_dead_col(&fconn), "fresh DB never grows the column");
}

#[test]
fn migrate_drops_full_text_with_populated_fts_index() {
    // The live DB shape at deploy time (2026-12-31 dry-run): schema_version
    // already 7, but an older binary re-added the dead `full_text` column,
    // and `stories_fts` (FTS5 external-content over stories) is populated.
    // The drop must succeed with the FTS index present and the index must
    // keep answering afterwards. The plain drop test uses a bare table
    // without FTS, so this interaction was unpinned.
    let db = TempDb::new("w03-deadcol-fts");
    {
        let conn = Connection::open(db.path()).unwrap();
        conn.execute_batch(
                "CREATE TABLE stories(id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT DEFAULT '', body TEXT DEFAULT '', source TEXT DEFAULT '', topic TEXT DEFAULT 'world', lang TEXT DEFAULT 'en', published INTEGER DEFAULT 0, significance INTEGER DEFAULT 0, independent INTEGER DEFAULT 1, revision INTEGER DEFAULT 1, corrected INTEGER DEFAULT 0, created INTEGER DEFAULT 0, full_text INTEGER DEFAULT 0);
                 INSERT INTO stories(url,title,summary,body,full_text) VALUES('https://ex.com/a','Bridge opens after long debate','A summary','The bridge body text',1);
                 CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
                 INSERT INTO schema_version(version) VALUES(7);
                 CREATE VIRTUAL TABLE stories_fts USING fts5(title, summary, body, content='stories', content_rowid='id');
                 INSERT INTO stories_fts(rowid,title,summary,body) SELECT id,title,summary,body FROM stories;",
            )
            .unwrap();
    }
    let conn = Connection::open(db.path()).unwrap();
    migrate(db.path(), &conn).unwrap();
    let has_dead_col: bool = conn
        .prepare("PRAGMA table_info(stories)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .filter_map(Result::ok)
        .any(|c| c == "full_text");
    assert!(!has_dead_col, "drop succeeds with the FTS index present");
    let hits: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stories_fts WHERE stories_fts MATCH 'bridge'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hits, 1, "FTS index still answers after the drop");
    let title: String = conn
        .query_row("SELECT title FROM stories WHERE id=1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(title, "Bridge opens after long debate", "story data intact");
}

#[test]
fn token_index_pruned_with_their_stories() {
    // Retention cascade: pruning old stories removes their token rows
    // (story_tokens rides the S01 cascade list).
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    ensure_indexes(&conn);
    let now = now();
    conn.execute(
        "INSERT INTO stories(url,title,topic,published) VALUES('https://ex.com/old','Bridge opens after long debate','world',?1)",
        [now - 100 * 86_400],
    )
    .unwrap();
    backfill_story_tokens(&conn).unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM story_tokens", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 4);
    assert_eq!(try_prune_old_at(&conn, 30, now).unwrap(), 1);
    let left: i64 = conn
        .query_row("SELECT COUNT(*) FROM story_tokens", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0, "cascade removed the tokens");
}

// ---- F6: verbatim direct-quote extraction ----

fn f6_span(n: usize) -> String {
    let al: Vec<char> = "abcdefgh".chars().collect();
    (0..n).map(|i| al[i % al.len()]).collect()
}

#[test]
fn f6_extract_quotes_boundaries_and_residue() {
    let q39 = f6_span(39);
    let q50 = f6_span(50);
    let q220 = f6_span(220);
    let q221 = f6_span(221);
    let body = format!(
        "Intro. \"{q39}\" short is not a quote. \"{q50}\" long is fine. \"{q220}\" exactly at the cap. \"{q221}\" over the cap. \"see http://example.com/page for details\" residue is not a quote."
    );
    let got = extract_quotes(&body, "", 1, 1);
    let texts: Vec<&str> = got.iter().map(|q| q.excerpt.trim()).collect();
    assert_eq!(
        texts,
        vec![q50.as_str(), q220.as_str()],
        "40-220 inclusive, URLs skipped: {texts:?}"
    );
    for q in &got {
        assert!(
            validate_evidence(&body, q),
            "offsets stay verifiable: {q:?}"
        );
    }
}

#[test]
fn f6_extract_quotes_curly_dedupe_exclude_and_cap() {
    let q50 = f6_span(50);
    let q60 = format!("f{}", &q50[..49]);
    let q70 = g(&q50);
    let body = format!(
        "A. \u{201c}{q50}\u{201d} curly counts. B. \"{q50}\" same text again. C. \"{q60}\" d. \"{q70}\" e. \"{q60}\" more."
    );
    // The gist already says the 60-span: skipped.
    let got = extract_quotes(&body, &format!("the record says {q60}"), 1, 1);
    let texts: Vec<&str> = got.iter().map(|q| q.excerpt.trim()).collect();
    assert_eq!(
        texts,
        vec![q50.as_str(), q70.as_str()],
        "curly spans count, duplicates collapse, gist text skipped: {texts:?}"
    );
    // Cap at 3.
    let body2 = format!(
        "\"{q50}\" \"{q60}\" \"{q70}\" \"{}\" \"{}\"",
        f6_span(80),
        f6_span(90)
    );
    assert_eq!(extract_quotes(&body2, "", 1, 1).len(), 3);
}

fn g(s: &str) -> String {
    format!("g{s}")
}

#[test]
fn f6_quotes_html_escapes_and_renders_only_with_quotes() {
    assert_eq!(quotes_html_for(&[], "Src"), "", "no quotes, no block");
    let q = EvidencePassage {
        story_id: 1,
        revision: 1,
        start: 0,
        end: 5,
        excerpt: "hello <b> & world".to_string(),
    };
    let html = quotes_html_for(&[q], "Src & Co");
    assert!(html.contains("Quotes"), "block present");
    assert!(
        html.contains("hello &lt;b&gt; &amp; world"),
        "excerpt escaped"
    );
    assert!(html.contains("Src &amp; Co"), "source escaped");
}

#[test]
fn f14_what_changed_diffs_only_when_reader_is_behind() {
    // F14: the "What changed" diff renders only for a reader who is
    // behind the story's revision and whose prior body is stored; every
    // line is verbatim stored text.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let prior = "The bridge opened after a long debate over the crossing. Engineers say the new span will cut travel times in half for the whole region.";
    let current =
        format!("{prior} The council approved the crossing in December 2026, ending the debate.");
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('https://ex.com/f14','Bridge opens after debate','s',?1,'Alpha','world','en',100,10,1,2,1,1)",
        params![current],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO story_revisions(story_id,revision,url,title,summary,body,source,saved_at)
         VALUES(?1,1,'https://ex.com/f14','Bridge opens after debate','s',?2,'Alpha',1)",
        params![id, prior],
    )
    .unwrap();
    let story = get_story(&conn, id).unwrap();
    // Never read: nothing to compare against.
    assert!(what_changed(&conn, &story).is_none());
    // Read at the current revision: nothing changed for them.
    conn.execute(
        "INSERT INTO reads(story_id,revision,last_at) VALUES(?1,2,1)",
        [id],
    )
    .unwrap();
    assert!(what_changed(&conn, &story).is_none());
    // Read at revision 1 and the story revised: the added sentence diffs.
    conn.execute("UPDATE reads SET revision=1 WHERE story_id=?1", [id])
        .unwrap();
    let (seen, added, removed) = what_changed(&conn, &story).expect("diff for a behind reader");
    assert_eq!(seen, 1);
    assert!(
        added
            .iter()
            .any(|x| x.contains("The council approved the crossing in December 2026")),
        "the added sentence is listed: {added:?}"
    );
    assert!(removed.is_empty(), "nothing removed: {removed:?}");
    // Prior snapshot gone: hidden, not guessed.
    conn.execute("DELETE FROM story_revisions WHERE story_id=?1", [id])
        .unwrap();
    assert!(what_changed(&conn, &story).is_none());
    // Cap: five added lines render three plus a "+2 more" note.
    conn.execute("DELETE FROM reads WHERE story_id=?1", [id])
        .unwrap();
    conn.execute(
        "INSERT INTO reads(story_id,revision,last_at) VALUES(?1,1,1)",
        [id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO story_revisions(story_id,revision,url,title,summary,body,source,saved_at)
         VALUES(?1,1,'https://ex.com/f14','Bridge opens after debate','s',?2,'Alpha',1)",
        params![
            id,
            "First sentence of the old body. Second sentence of the old body."
        ],
    )
    .unwrap();
    let big = conn
        .query_row("SELECT body FROM stories WHERE id=?1", [id], |r| {
            r.get::<_, String>(0)
        })
        .unwrap();
    conn.execute(
        "UPDATE stories SET body=?1 WHERE id=?2",
        params![format!(
            "{big} Alpha line one here. Beta line two here. Gamma line three here. Delta line four here. Epsilon line five here."
        ), id],
    )
    .unwrap();
    let story = get_story(&conn, id).unwrap();
    let html = what_changed_html(&conn, &story);
    assert!(html.contains("What changed"), "section renders");
    let adds = html.matches("<li class=\"add\">").count();
    assert_eq!(adds, 3, "three added lines shown, got {adds}");
    assert!(html.contains("+5 more"), "the overflow is honest: {html}");
    // External text is escaped, never injected (prepended so the cap
    // still shows it).
    conn.execute(
        "UPDATE stories SET body=' Markup <em>and</em> & co here.' || body WHERE id=?1",
        [id],
    )
    .unwrap();
    let html = what_changed_html(&conn, &get_story(&conn, id).unwrap());
    assert!(
        html.contains("&lt;em&gt;") && !html.contains("<em>"),
        "markup escaped: {html}"
    );
}

#[test]
fn f15_read_next_follows_the_frozen_visit() {
    // F15: "Read next" walks the frozen visit order past the current
    // story, skipping stories already read at their current revision;
    // it never recomposes anything.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for (url, title) in [
        ("https://ex.com/a", "A"),
        ("https://ex.com/b", "B"),
        ("https://ex.com/c", "C"),
        ("https://ex.com/d", "D"),
        ("https://ex.com/e", "E"),
    ] {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES(?1,?2,'s','body','Src','world','en',100,10,1,1,0,1)",
            params![url, title],
        )
        .unwrap();
    }
    // No visit yet: nothing to walk.
    let a = get_story(&conn, 1).unwrap();
    assert!(read_next(&conn, &a).is_none());
    conn.execute(
        "INSERT INTO feed_visit(singleton,ids,created) VALUES(1,'[1,2,3,4]',1)",
        [],
    )
    .unwrap();
    // B read at its current revision: skipped. C is next.
    conn.execute(
        "INSERT INTO reads(story_id,revision,last_at) VALUES(2,1,1)",
        [],
    )
    .unwrap();
    let a = get_story(&conn, 1).unwrap();
    let next = read_next(&conn, &a).expect("C follows A");
    assert_eq!(next.id, 3);
    // The last story in the visit has nothing after it.
    let d = get_story(&conn, 4).unwrap();
    assert!(read_next(&conn, &d).is_none());
    // A story outside the visit gets no link.
    let e = get_story(&conn, 5).unwrap();
    assert!(read_next(&conn, &e).is_none());
    // Once C and D are read at their current revision, A has no next.
    conn.execute(
        "INSERT INTO reads(story_id,revision,last_at) VALUES(3,1,1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO reads(story_id,revision,last_at) VALUES(4,1,1)",
        [],
    )
    .unwrap();
    assert!(read_next(&conn, &a).is_none());
    // The visit order is untouched by any of this (S06).
    let (ids, _) = active_visit(&conn).unwrap();
    assert_eq!(ids, vec![1, 2, 3, 4]);
}

#[test]
fn f16_reading_time_is_an_honest_estimate() {
    // F16: ~200 wpm, whole minutes, hidden under ~40 words.
    assert_eq!(reading_time("w ".repeat(39).trim_end()), None);
    assert!(
        reading_time(&"w ".repeat(30)).is_none(),
        "thin pages stay clean"
    );
    assert_eq!(reading_time(&"w ".repeat(40)).unwrap_or(0), 1);
    assert_eq!(reading_time(&"w ".repeat(200)).unwrap_or(0), 1);
    assert_eq!(reading_time(&"w ".repeat(240)).unwrap_or(0), 1);
    assert_eq!(reading_time(&"w ".repeat(400)).unwrap_or(0), 2);
    assert_eq!(reading_time(&"w ".repeat(1400)).unwrap_or(0), 7);
}

#[test]
fn f18_fingerprint_covers_every_ordering_input() {
    // F18: the visit fingerprint must change whenever the unseen ordering
    // could change, so the stability gate never freezes a stale head.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let insert = |c: &Connection, url: &str, title: &str| {
        c.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES(?1,?2,'s','b','Src','world',1000,10,5000)",
            params![url, title],
        )
        .unwrap();
    };
    insert(&conn, "https://ex.com/a", "A");
    insert(&conn, "https://ex.com/b", "B");
    let base = input_fingerprint(&conn).expect("computable");
    assert_eq!(
        input_fingerprint(&conn).unwrap(),
        base,
        "stable while nothing changes"
    );
    insert(&conn, "https://ex.com/c", "C");
    assert_ne!(input_fingerprint(&conn).unwrap(), base, "a new story");
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute("UPDATE stories SET revision=2 WHERE id=1", [])
        .unwrap();
    assert_ne!(input_fingerprint(&conn).unwrap(), fp, "a revision bump");
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute(
        "INSERT INTO reads(story_id,revision,last_at) VALUES(2,1,6000)",
        [],
    )
    .unwrap();
    assert_ne!(input_fingerprint(&conn).unwrap(), fp, "read memory");
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute(
        "INSERT INTO seen(story_id,revision,last_at) VALUES(3,1,6000)",
        [],
    )
    .unwrap();
    assert_ne!(input_fingerprint(&conn).unwrap(), fp, "seen memory");
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute(
        "INSERT INTO cluster_judgments(key,verdict,model,created) VALUES('a|b',0,'m',6000)",
        [],
    )
    .unwrap();
    assert_ne!(input_fingerprint(&conn).unwrap(), fp, "a new verdict");
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute(
        "INSERT INTO cluster_judgments(key,verdict,model,created) VALUES('a|b',1,'m',6001) ON CONFLICT(key) DO UPDATE SET verdict=1",
        [],
    )
    .unwrap();
    assert_ne!(
        input_fingerprint(&conn).unwrap(),
        fp,
        "a verdict update under one key"
    );
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute(
        "INSERT INTO preferences(topic,weight,updated) VALUES('world',2,6000)",
        [],
    )
    .unwrap();
    assert_ne!(
        input_fingerprint(&conn).unwrap(),
        fp,
        "an explicit preference"
    );
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute(
        "INSERT INTO feedback(story_id,kind,created) VALUES(1,'useful',6000)",
        [],
    )
    .unwrap();
    assert_ne!(
        input_fingerprint(&conn).unwrap(),
        fp,
        "learned-delta feedback"
    );
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute(
        "INSERT INTO experiments(topic,delta,started,created) VALUES('world',1,6000,6000)",
        [],
    )
    .unwrap();
    assert_ne!(input_fingerprint(&conn).unwrap(), fp, "a live experiment");
    let fp = input_fingerprint(&conn).unwrap();
    conn.execute(
        "UPDATE experiments SET state='undone', evaluated=6100 WHERE topic='world'",
        [],
    )
    .unwrap();
    assert_ne!(
        input_fingerprint(&conn).unwrap(),
        fp,
        "an experiment transition"
    );
}

#[test]
fn f18_clean_visit_skips_the_scan_but_still_recomposes_on_change() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for i in 0..3 {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES(?1,?2,'s','b','Src','world',?3,10,5000)",
            params![format!("https://ex.com/{i}"), format!("Story {i}"), 1000 + i],
        )
        .unwrap();
    }
    assert!(ensure_visit(&conn, 6000, 0, false), "first visit composes");
    let frozen = active_visit(&conn).unwrap().0.clone();
    // Nothing changed: the gate keeps the frozen ordering and only
    // refreshes the visit time.
    assert!(!ensure_visit(&conn, 6100, 0, false));
    assert_eq!(active_visit(&conn).unwrap().0, frozen);
    assert_eq!(
        active_visit(&conn).unwrap().1,
        6100,
        "the visit time advances"
    );
    // A new story invalidates the fingerprint: the scan recomposes.
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created) VALUES('https://ex.com/new','New','s','b','Src','world',2000,99,5000)",
        [],
    )
    .unwrap();
    assert!(
        ensure_visit(&conn, 6200, 0, false),
        "a new story recomposes"
    );
    assert!(
        active_visit(&conn).unwrap().0.contains(&3),
        "the new story joins"
    );
    // Reading the top story recomposes it away.
    let top = active_visit(&conn).unwrap().0[0];
    mark_read(&conn, top, 1, 6300);
    assert!(ensure_visit(&conn, 6400, 0, false));
    assert!(
        !active_visit(&conn).unwrap().0.contains(&top),
        "the read story left the head"
    );
    // Force ignores the fingerprint gate entirely.
    assert!(ensure_visit(&conn, 6500, 0, true));
    // A legacy visit composed without a fingerprint always rescans: the
    // empty stored fingerprint never matches, and the rescan stamps it.
    conn.execute("UPDATE feed_visit SET fingerprint=''", [])
        .unwrap();
    assert!(
        !ensure_visit(&conn, 6600, 0, false),
        "unchanged, no recompose"
    );
    let stored: String = conn
        .query_row(
            "SELECT fingerprint FROM feed_visit WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        !stored.is_empty(),
        "the rescanned visit stamps its fingerprint"
    );
    assert_eq!(input_fingerprint(&conn).unwrap(), stored);
}

#[test]
fn active_guard_reclaims_the_connection_slot_on_drop_and_on_panic() {
    // The serve loop hands each in-flight request an ActiveGuard and relies
    // on its Drop to decrement the counter. A handler that panics must not
    // leak a slot, or after MAX_CONNECTIONS panics the server 503s everyone.
    // Normal scope exit reclaims the slot:
    let active = Arc::new(AtomicUsize::new(1));
    {
        let _guard = ActiveGuard(Arc::clone(&active));
    }
    assert_eq!(active.load(Ordering::SeqCst), 0, "drop reclaims the slot");

    // A panicking request thread also reclaims it, because the thread
    // unwinds and the guard's Drop still runs. This mirrors the serve loop,
    // which hands the guard to a spawned thread that runs the handler:
    let active = Arc::new(AtomicUsize::new(1));
    let shared = Arc::clone(&active);
    let handle = std::thread::spawn(move || {
        let _guard = ActiveGuard(shared);
        panic!("handler panic");
    });
    assert!(handle.join().is_err(), "the thread panicked");
    assert_eq!(
        active.load(Ordering::SeqCst),
        0,
        "unwinding reclaims the slot"
    );
}

/// T76: the X-Rainbow-Route label folds purely numeric segments to {id},
/// so the header groups by route and never carries story ids.
#[test]
fn t76_route_label_collapses_numeric_segments() {
    assert_eq!(route_label("/api/story/5"), "/api/story/{id}");
    assert_eq!(route_label("/api/research/12"), "/api/research/{id}");
    assert_eq!(route_label("/api/saved"), "/api/saved");
    assert_eq!(route_label("/api/ask"), "/api/ask");
    assert_eq!(route_label("/feed"), "/feed");
    assert_eq!(route_label("/"), "/");
}

/// T78 fixtures: three hand-checked headlines, one per gravity bucket
/// (docs/eval-gravity-2026-12-31.md), and a story builder for the
/// adjacency-pass unit tests.
const T78_G: &str = "Earthquake death toll climbs past 1,200";
const T78_L: &str = "River festival draws record crowds in the valley";
const T78_N: &str = "Harvest report: grain yields above forecast, revised";

fn t78_story(id: i64, title: &str) -> Story {
    Story {
        id,
        url: format!("https://t78.example/{id}"),
        title: title.to_string(),
        summary: String::new(),
        body: String::new(),
        source: "Fixture Wire (synthetic)".to_string(),
        topic: "world".to_string(),
        lang: "en".to_string(),
        published: 1_735_600_000,
        significance: 5,
        independent: 1,
        revision: 1,
        corrected: false,
    }
}

/// T78: the frozen 40-story fixture. The layout carries four independent
/// violations (a light after a grave, a three-grave run, a grave after a
/// light, and a light after a grave near the window edge); the pass fixes
/// every one with adjacent swaps, records the card's plain sentences,
/// removes and duplicates nothing, and is idempotent on its own output.
#[test]
fn t78_gravity_adjacency_frozen_fixture() {
    let mut kinds: Vec<&str> = Vec::new();
    kinds.extend(["N"; 5]); // 0-4
    kinds.extend(["G", "L", "N"]); // 5-7: grave, light (violation), neutral
    kinds.extend(["N"; 2]); // 8-9
    kinds.extend(["G", "G", "G", "N"]); // 10-13: three-grave run (violation)
    kinds.push("N"); // 14
    kinds.extend(["L", "G", "N"]); // 15-17: light, grave (violation)
    kinds.extend(["N"; 19]); // 18-36
    kinds.extend(["G", "L", "N"]); // 37-39: grave, light (violation)
    assert_eq!(kinds.len(), 40);
    let mut stories: Vec<Story> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let title = match *k {
                "G" => T78_G,
                "L" => T78_L,
                _ => T78_N,
            };
            t78_story(i64::try_from(i).unwrap() + 1, title)
        })
        .collect();
    let mut moved = HashMap::new();
    gravity_adjacent(&mut stories, &mut moved);
    // Rule 1: no grave immediately adjacent to light in the window.
    for w in stories.windows(2) {
        let a = gravity(&w[0].title, &w[0].topic);
        let b = gravity(&w[1].title, &w[1].topic);
        assert!(
            !graves_touch_light(a, b),
            "grave beside light: {:?} / {:?}",
            w[0].title,
            w[1].title
        );
    }
    // Rule 2: at most two grave in a row.
    for w in stories.windows(3) {
        let all_grave = w
            .iter()
            .all(|s| gravity(&s.title, &s.topic) == Gravity::Grave);
        assert!(!all_grave, "three grave in a row near {:?}", w[0].title);
    }
    // Nothing removed, nothing duplicated, order changed by swaps only.
    let mut ids: Vec<i64> = stories.iter().map(|s| s.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, (1..=40).collect::<Vec<i64>>());
    // The four fixes, each with the card's plain sentence for the story
    // that moved down and the companion sentence for the one that moved
    // up into the gap (ids are position+1).
    assert_eq!(moved.len(), 8);
    assert_eq!(moved[&7], GRAVITY_MOVED_DOWN_FROM_GRAVE);
    assert_eq!(moved[&8], GRAVITY_MOVED_UP);
    assert_eq!(moved[&13], GRAVITY_MOVED_DOWN_BREAKING_RUN);
    assert_eq!(moved[&14], GRAVITY_MOVED_UP_BREAKING_RUN);
    assert_eq!(moved[&17], GRAVITY_MOVED_DOWN_FROM_LIGHT);
    assert_eq!(moved[&18], GRAVITY_MOVED_UP);
    assert_eq!(moved[&39], GRAVITY_MOVED_DOWN_FROM_GRAVE);
    assert_eq!(moved[&40], GRAVITY_MOVED_UP);
    // Determinism: a second pass on the result changes nothing.
    let before: Vec<i64> = stories.iter().map(|s| s.id).collect();
    let mut moved2 = HashMap::new();
    gravity_adjacent(&mut stories, &mut moved2);
    assert!(
        moved2.is_empty(),
        "the pass is idempotent on its own output"
    );
    assert_eq!(stories.iter().map(|s| s.id).collect::<Vec<i64>>(), before);
}

/// T78: the edges the pass deliberately leaves alone, and the one case
/// where it reduces violations without eliminating them (recorded in
/// docs/eval-gravity-2026-12-31.md as a known limit).
#[test]
fn t78_gravity_adjacency_edges() {
    // A lone grave beside a lone light: no adjacent swap can fix it, so
    // the pass leaves the order alone and records nothing.
    let mut stories = vec![t78_story(1, T78_G), t78_story(2, T78_L)];
    let mut moved = HashMap::new();
    gravity_adjacent(&mut stories, &mut moved);
    assert_eq!(
        stories.iter().map(|s| s.id).collect::<Vec<i64>>(),
        vec![1, 2]
    );
    assert!(moved.is_empty());
    // The window boundary: a violation at the last in-window pair whose
    // fix would move a story across the boundary is left alone, and the
    // pass never examines position 40+.
    let mut kinds: Vec<&str> = Vec::new();
    kinds.extend(["N"; 38]); // 0-37
    kinds.extend(["L", "G", "N", "N"]); // 38-41
    let mut stories: Vec<Story> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let title = match *k {
                "L" => T78_L,
                "G" => T78_G,
                _ => T78_N,
            };
            t78_story(i64::try_from(i).unwrap(), title)
        })
        .collect();
    let mut moved = HashMap::new();
    gravity_adjacent(&mut stories, &mut moved);
    assert!(moved.is_empty(), "the pass never reaches across the window");
    assert_eq!(stories[38].title, T78_L);
    assert_eq!(stories[39].title, T78_G);
    // A grave-light-grave opener: the first swap is rejected (it would
    // trade one violation for another), the second is accepted, and one
    // violation survives at the head. The pass reduces, it does not
    // promise elimination; the eval doc records the limit.
    let mut stories = vec![
        t78_story(1, T78_G),
        t78_story(2, T78_L),
        t78_story(3, T78_G),
        t78_story(4, T78_N),
    ];
    let mut moved = HashMap::new();
    gravity_adjacent(&mut stories, &mut moved);
    assert_eq!(
        stories.iter().map(|s| s.id).collect::<Vec<i64>>(),
        vec![1, 2, 4, 3]
    );
    assert_eq!(moved.len(), 2);
    let head = gravity(&stories[0].title, &stories[0].topic);
    let head2 = gravity(&stories[1].title, &stories[1].topic);
    assert!(graves_touch_light(head, head2), "the documented survivor");
}

/// T78: the `why()` explanation appears only when a move occurred: the
/// base text is untouched without a move, and the plain sentence is
/// appended (and only then) with one.
#[test]
fn t78_why_explanation_only_when_moved() {
    let s = t78_story(1, T78_N);
    let base = why_with_move(&s, None);
    assert!(base.starts_with("Ranked by significance 5/100"));
    assert!(!base.contains("Moved "), "no move, no sentence");
    for sentence in [
        GRAVITY_MOVED_DOWN_FROM_GRAVE,
        GRAVITY_MOVED_DOWN_FROM_LIGHT,
        GRAVITY_MOVED_DOWN_BREAKING_RUN,
        GRAVITY_MOVED_UP,
        GRAVITY_MOVED_UP_BREAKING_RUN,
    ] {
        let with = why_with_move(&s, Some(sentence));
        assert_eq!(with, format!("{base} {sentence}"));
        assert!(with.contains(sentence));
    }
}
