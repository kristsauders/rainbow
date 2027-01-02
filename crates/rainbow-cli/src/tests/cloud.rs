//! C01 tests: the cloud build profile lock. The gates the `rainbow-cloud`
//! binary enforces at startup are pure config checks in `rainbow-config`,
//! so these run in both builds; `scripts/cloud_check.sh` additionally
//! exercises the compiled cloud binary end to end (build with
//! `--features cloud`, refuse a local profile, refuse images on, serve).
use rainbow_config::{cloud_posture_errors, parse_config, profile, require_cloud_profile};
// C03/C04: the topics-page unit tests run only in the cloud build (the
// page itself is cloud-only); the Connection import stays ungated because
// the C04 pipeline tests run in both builds.
use rusqlite::Connection;

#[test]
fn c01_cloud_binary_requires_cloud_profile() {
    // The cloud build runs only on an explicit `profile = "cloud"`.
    let (entries, _) = parse_config("profile = \"cloud\"\n[ui]\ntheme = \"auto\"\n");
    assert!(require_cloud_profile(&entries).is_ok());
    // A local profile, a missing profile, or an invalid value all refuse,
    // and the error names the key plainly (no paths, no secrets).
    let (entries, _) = parse_config("profile = \"local\"\n");
    let err = require_cloud_profile(&entries).unwrap_err();
    assert!(err.contains("profile = \"cloud\""), "{err}");
    let (entries, _) = parse_config("[ui]\ntheme = \"auto\"\n");
    assert!(require_cloud_profile(&entries).is_err(), "missing profile");
    let (entries, _) = parse_config("profile = \"banana\"\n");
    assert!(require_cloud_profile(&entries).is_err(), "invalid profile");
    // The local build keeps its default: absent means `local`, and the
    // local build accepts either value (cloud-plan.md §3.1).
    let (entries, _) = parse_config("[ui]\ntheme = \"auto\"\n");
    assert_eq!(profile(&entries).unwrap(), "local");
    let (entries, _) = parse_config("profile = \"cloud\"\n");
    assert_eq!(profile(&entries).unwrap(), "cloud");
    let (entries, _) = parse_config("profile = \"banana\"\n");
    assert!(profile(&entries).is_err(), "invalid value is named");
}

#[test]
fn c01_cloud_profile_rejects_images_on() {
    // The cloud serves no images: the feature flag and the image fetch
    // job are posture violations; the errors name the keys plainly.
    let (entries, _) = parse_config("profile = \"cloud\"\n[feature]\nimages = \"on\"\n");
    let errors = cloud_posture_errors(&entries);
    assert!(
        errors.iter().any(|e| e.contains("feature.images")),
        "{errors:?}"
    );
    let (entries, _) = parse_config("profile = \"cloud\"\n[fetch]\nimages.enabled = \"1\"\n");
    let errors = cloud_posture_errors(&entries);
    assert!(
        errors.iter().any(|e| e.contains("fetch.images.enabled")),
        "{errors:?}"
    );
    // "on" is case-insensitive, like every other feature flag.
    let (entries, _) = parse_config("profile = \"cloud\"\n[feature]\nimages = \"ON\"\n");
    assert!(!cloud_posture_errors(&entries).is_empty(), "ON is on");
    // A clean cloud config has no violations.
    let (entries, _) = parse_config("profile = \"cloud\"\n[feature]\nimages = \"off\"\n");
    assert!(
        cloud_posture_errors(&entries).is_empty(),
        "images off is clean"
    );
    let (entries, _) = parse_config("profile = \"cloud\"\n");
    assert!(
        cloud_posture_errors(&entries).is_empty(),
        "bare cloud config is clean"
    );
}

#[test]
fn c02_cloud_nav_items_are_the_four_public_pages() {
    // C02: the cloud header nav contract. Both builds compile this list;
    // the c02 HTTP tests compare the rendered nav against it, so the
    // markup can never drift from the matrix.
    assert_eq!(
        crate::render::CLOUD_NAV_ITEMS,
        [
            ("Feed", "/feed"),
            ("Topics", "/topics"),
            ("Search", "/search"),
            ("About", "/about"),
        ]
    );
}

#[cfg(not(feature = "cloud"))]
#[test]
fn c02_local_nav_markup_is_pinned() {
    // C02: the local nav keeps every local surface, byte for byte — the
    // cloud trim must not touch it.
    let html = crate::page("T", "x");
    let start = html.find("<nav aria-label=\"Main\">").expect("nav present");
    let end = html[start..]
        .find("</nav>")
        .map(|e| start + e + "</nav>".len())
        .expect("nav closed");
    assert_eq!(
        &html[start..end],
        "<nav aria-label=\"Main\"><a href=\"/feed\">Feed</a><a href=\"/topics\">Topics</a>\
         <a href=\"/saved\">Saved</a><a href=\"/sources\">Sources</a><a href=\"/search\">Search</a>\
         <a href=\"/what-changed\">Changes</a><a href=\"/settings\">Settings</a></nav>"
    );
}

#[cfg(not(feature = "cloud"))]
#[test]
fn c22_feature_flag_list_is_the_original_twelve_in_order() {
    // C22: the /stats feature contract is frozen - the original twelve
    // flags, in the original order. Cloud work must not add, drop or
    // reorder one unnoticed (the defaults live in rainbow-config: an
    // absent flag is off; the temp-home E2E pins the fresh-home values).
    assert_eq!(
        crate::router::KNOWN_FEATURES,
        [
            "gravity",
            "forms",
            "voices",
            "ask_questions",
            "ask_stream",
            "content_visibility",
            "prefetch",
            "header_autohide",
            "why_view",
            "mobile_headlines",
            "lemmy_threads",
            "images",
        ]
    );
}

#[cfg(feature = "cloud")]
#[test]
fn c03_cloud_topics_page_has_picker_chip_and_cards() {
    // C03: the cloud /topics page renders the picker, the pre-rendered
    // chip and every story card with its data-topic. The selection lives
    // only in the browser; the page itself never varies per visitor.
    use rainbow_store::SCHEMA;
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    for (topic, title) in [
        ("science", "Fixture picker science story"),
        ("world", "Fixture picker world story"),
        ("retro", "Fixture picker unknown-topic story"),
    ] {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
             VALUES(?1,?2,'','','Fixture Wire (synthetic)',?3,'en',1760000000,3,1,1,0,0)",
            rusqlite::params![format!("https://fixture.invalid/{topic}"), title, topic],
        )
        .unwrap();
    }
    // C08: the page renders relative times from the clock it is given
    // (the sealed cache passes the window clock); the unit test pins one.
    let html = crate::render::cloud_topics_html(&conn, 1_760_000_000);
    // Picker, chip and cards are all server-rendered.
    assert!(html.contains("id=\"topic-picker\""), "picker present");
    assert!(html.contains("id=\"topic-chip\""), "chip present");
    assert!(
        html.contains("Showing all stories"),
        "chip starts unfiltered"
    );
    for topic in ["science", "world", "retro"] {
        assert!(
            html.contains(&format!("value=\"{topic}\"")),
            "picker row for {topic}"
        );
        assert!(
            html.contains(&format!("data-topic=\"{topic}\"")),
            "card carries {topic}"
        );
        assert!(
            html.contains(&format!("href=\"/feed?topic={topic}\"")),
            "card keeps the ?topic= link for {topic}"
        );
    }
    // Curated description for a known topic, honest fallback otherwise.
    assert!(html.contains("Science and research"), "known topic blurb");
    assert!(
        html.contains("Stories tagged retro"),
        "unknown topic fallback"
    );
    // Live counts with the story/stories wording.
    assert!(html.contains("1 story</span>"), "singular count");
    // Story titles and the noscript fallback are in the page.
    assert!(html.contains("Fixture picker science story"), "story card");
    assert!(html.contains("JavaScript is off"), "noscript note");
    // No inline handlers anywhere on the page (CSP-safe).
    for banned in ["onclick=", "onchange=", "oninput=", "onsubmit="] {
        assert!(!html.contains(banned), "no inline handler {banned}");
    }
}

#[cfg(feature = "cloud")]
#[test]
fn c03_cloud_topics_page_empty_state_has_no_picker() {
    // An empty corpus renders the honest empty line, not a dead picker.
    use rainbow_store::SCHEMA;
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let html = crate::render::cloud_topics_html(&conn, 1_760_000_000);
    assert!(html.contains("No topics yet"), "empty state");
    assert!(!html.contains("topic-picker"), "no picker without topics");
    assert!(!html.contains("topic-chip"), "no chip without topics");
}

/// A synthetic fixture story with a body over the 160-char summary floor
/// and the title's keywords in it, so the extractive path has something
/// to work with. Fixture text only, like the seeded corpus.
fn c04_fixture_story(conn: &Connection, url: &str) -> super::Story {
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES(?1,'Moon landing anniversary prompts new look at lunar samples','','A fictional fixture story about the moon landing anniversary. Researchers describe a fresh analysis of archived lunar samples, and what the new look at the samples could still teach about the early solar system. The review of the archived lunar material continues.',
         'Fixture Wire (synthetic)','science','en',1760000000,3,1,1,0,0)",
        [url],
    )
    .unwrap();
    super::get_story(conn, conn.last_insert_rowid()).unwrap()
}

#[cfg(feature = "cloud")]
#[test]
fn c04_missing_key_falls_back() {
    // C04: the cloud build with the allowlisted remote provider selected
    // for the summary task, but no key available, falls back to the
    // extractive gist instead of failing or fabricating. The env var name
    // is deliberately absurd so the key lookup cannot succeed on any
    // machine, and key resolution fails before any transport runs - the
    // unit tests never call the internet.
    use super::generate_summary_with;
    use rainbow_store::SCHEMA;
    let (entries, unknown) = parse_config(
        "profile = \"cloud\"\n\
         [agent]\nsummary.strategy = \"model\"\n\
         [model]\n\
         summary.endpoint = \"https://openrouter.ai/api/v1\"\n\
         summary.model = \"deepseek/deepseek-v4.1-flash\"\n\
         summary.api_key = \"env:RAINBOW_C04_UNITTEST_KEY_MUST_BE_UNSET\"\n",
    );
    assert!(
        unknown.is_empty(),
        "cloud summary config is known: {unknown:?}"
    );
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = c04_fixture_story(&conn, "https://fixture.invalid/c04-missing-key");
    let (gist, model, _cites, _timeline, _sent) =
        generate_summary_with(&entries, &conn, &story).expect("extractive fallback");
    assert_eq!(model, "extractive", "no key: extractive, not a model gist");
    assert!(!gist.is_empty(), "the fallback gist is still served");
}

#[test]
fn c04_local_profile_never_selects_remote() {
    // C04: loopback-only stays loopback-only. A remote endpoint in the
    // config is never selected unless the cloud build AND the cloud
    // profile AND the task's provider all agree; here the profile is
    // local, so both builds must fall back to extractive without ever
    // reaching a transport. (In the cloud build the same is true for a
    // missing `profile` key; the cloud binary refuses those at startup
    // anyway.)
    use super::generate_summary_with;
    use rainbow_store::SCHEMA;
    let (entries, _) = parse_config(
        "profile = \"local\"\n\
         [agent]\nsummary.strategy = \"model\"\n\
         [model]\n\
         summary.endpoint = \"https://openrouter.ai/api/v1\"\n\
         summary.model = \"deepseek/deepseek-v4.1-flash\"\n",
    );
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = c04_fixture_story(&conn, "https://fixture.invalid/c04-local-profile");
    let (_gist, model, _cites, _timeline, _sent) =
        generate_summary_with(&entries, &conn, &story).expect("extractive fallback");
    assert_eq!(
        model, "extractive",
        "a remote endpoint never serves a local profile"
    );
}

/// C05: a synthetic story with an explicit body, for the input-shaping
/// tests. Fixture text only, like the seeded corpus.
#[cfg(feature = "cloud")]
fn c05_story_with_body(conn: &Connection, url: &str, title: &str, body: &str) -> super::Story {
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES(?1,?2,'',?3,'TestWire','science','en',1760000000,3,1,1,0,0)",
        rusqlite::params![url, title, body],
    )
    .unwrap();
    super::get_story(conn, conn.last_insert_rowid()).unwrap()
}

/// C05: the cloud remote-summary config the tests below drive. The key
/// env var name is deliberately absurd so the key lookup cannot succeed
/// on any machine: key resolution fails before any transport runs, so
/// these tests never call the internet (the budget claim fails even
/// earlier).
#[cfg(feature = "cloud")]
fn c05_cloud_entries(daily_limit: &str) -> Vec<(String, String)> {
    let (entries, unknown) = parse_config(&format!(
        "profile = \"cloud\"\n\
         [agent]\nsummary.strategy = \"model\"\n\
         [model]\n\
         summary.endpoint = \"https://openrouter.ai/api/v1\"\n\
         summary.model = \"deepseek/deepseek-v4.1-flash\"\n\
         summary.api_key = \"env:RAINBOW_C05_UNITTEST_KEY_MUST_BE_UNSET\"\n\
         summary.daily_limit = \"{daily_limit}\"\n"
    ));
    assert!(unknown.is_empty(), "C05 config is known: {unknown:?}");
    entries
}

#[cfg(feature = "cloud")]
#[test]
fn c05_daily_budget_stop_falls_back_extractive() {
    // C05: the atomic daily claim gates every remote call. With a limit
    // of 1, the first story charges the claim (the key-less attempt then
    // falls back), and the second story stops at the exhausted budget
    // without reaching key resolution - and the budget never overshoots.
    use super::generate_summary_with;
    use rainbow_store::SCHEMA;
    let entries = c05_cloud_entries("1");
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = c04_fixture_story(&conn, "https://fixture.invalid/c05-budget");
    let (_gist, model, _cites, _timeline, _sent) =
        generate_summary_with(&entries, &conn, &story).expect("extractive fallback");
    assert_eq!(model, "extractive", "key-less remote falls back");
    let used: i64 = conn
        .query_row(
            "SELECT used FROM budget_claims WHERE task='summary'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(used, 1, "the atomic claim charged the call");
    // Second call: budget exhausted -> extractive, no overshoot.
    let (_gist, model, _cites, _timeline, _sent) =
        generate_summary_with(&entries, &conn, &story).expect("extractive fallback");
    assert_eq!(model, "extractive", "exhausted budget: extractive");
    let used: i64 = conn
        .query_row(
            "SELECT used FROM budget_claims WHERE task='summary'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(used, 1, "the hard daily cap holds");

    // A budget already at the limit stops the call before any attempt.
    let conn2 = Connection::open_in_memory().unwrap();
    conn2.execute_batch(SCHEMA).unwrap();
    let story2 = c04_fixture_story(&conn2, "https://fixture.invalid/c05-budget-pre");
    conn2
        .execute(
            "INSERT INTO budget_claims(task,day,used) VALUES('summary',?1,1)",
            rusqlite::params![super::now() / 86_400],
        )
        .unwrap();
    let (_gist, model, _cites, _timeline, _sent) =
        generate_summary_with(&entries, &conn2, &story2).expect("extractive fallback");
    assert_eq!(model, "extractive", "a full budget never calls the model");
}

#[cfg(feature = "cloud")]
#[test]
fn c05_remote_input_is_cleaned_and_capped() {
    // C05 (cloud-plan.md §6 token economy): the remote input is the
    // title + cleaned text capped at input_max_chars, with the story
    // page's boilerplate strips applied first; cleaned-thin input never
    // reaches the model.
    use super::remote_summary_user;
    use rainbow_store::SCHEMA;
    let (entries, _) = parse_config(
        "profile = \"cloud\"\n\
         [agent]\nsummary.strategy = \"model\"\n\
         [model]\n\
         summary.endpoint = \"https://openrouter.ai/api/v1\"\n\
         summary.model = \"deepseek/deepseek-v4.1-flash\"\n\
         summary.input_max_chars = \"500\"\n",
    );
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let title = "Moon landing anniversary prompts new look at lunar samples";
    // A body well over the cap, carrying the trailing publisher credit
    // and a "Source:" credit the boilerplate strips drop.
    let prose = "Researchers describe a fresh analysis of archived lunar samples, and what the new look at the samples could still teach about the early solar system. ".repeat(8);
    let body = format!(
        "{prose}The post {title} appeared first on Example Site. Source: Example Site https://example.com/feed"
    );
    let story = c05_story_with_body(&conn, "https://fixture.invalid/c05-clean", title, &body);
    let user = remote_summary_user(&entries, &conn, &story, &body).expect("thick cleaned input");
    assert!(
        !user.contains("appeared first on"),
        "publisher credit dropped"
    );
    assert!(!user.contains("Example Site"), "site credit dropped");
    assert!(user.contains(title), "the title is in the input");
    let text = user.split_once("Text:\n").map_or("", |(_, t)| t);
    assert_eq!(
        text.chars().count(),
        500,
        "the text is capped at input_max_chars"
    );
    // Cleaned-thin input: no model spend on placeholders.
    let thin = "A fictional fixture story about the moon.";
    let story2 = c05_story_with_body(&conn, "https://fixture.invalid/c05-thin", "Thin", thin);
    assert!(
        remote_summary_user(&entries, &conn, &story2, thin).is_none(),
        "thin cleaned input never reaches the model"
    );
}

#[cfg(feature = "cloud")]
#[test]
fn c05_usage_cost_prefers_reported_then_estimate() {
    // C05: spend estimate/actual. A provider-reported cost is the actual;
    // with none, the configured unit prices estimate from tokens; with
    // neither, the spend stays unknown rather than guessed.
    use super::usage_cost;
    use rainbow_llm::remote::{ModelUsage, gist_call_settings};
    let (with_prices, _) = parse_config(
        "[model]\n\
         summary.estimate_prompt_usd_per_1k = \"0.001\"\n\
         summary.estimate_completion_usd_per_1k = \"0.002\"\n",
    );
    let settings = gist_call_settings(&with_prices, "summary");
    let reported = ModelUsage {
        prompt_tokens: 1200,
        completion_tokens: 80,
        total_tokens: 1280,
        cost: Some(0.00031),
    };
    assert_eq!(
        usage_cost(&reported, &settings),
        (Some(0.00031), false),
        "a reported cost is the actual"
    );
    let unreported = ModelUsage {
        prompt_tokens: 1000,
        completion_tokens: 500,
        total_tokens: 1500,
        cost: None,
    };
    let (cost, estimated) = usage_cost(&unreported, &settings);
    assert!(
        (cost.unwrap_or(-1.0) - 0.002).abs() < 1e-12,
        "estimate from unit prices: {cost:?}"
    );
    assert!(estimated, "the row is marked as an estimate");
    // No unit prices configured: unknown spend, never a guess.
    let (bare_entries, _) = parse_config("[model]\nsummary.model = \"m\"\n");
    let bare = gist_call_settings(&bare_entries, "summary");
    assert_eq!(usage_cost(&unreported, &bare), (None, false));
}

#[cfg(feature = "cloud")]
#[test]
fn c05_store_model_usage_records_row() {
    // C05: the usage row lands with tokens, cost and the estimate flag;
    // never a prompt or response body (the table has no column for one).
    use super::store_model_usage;
    use rainbow_llm::remote::ModelUsage;
    use rainbow_store::SCHEMA;
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let usage = ModelUsage {
        prompt_tokens: 1200,
        completion_tokens: 80,
        total_tokens: 1280,
        cost: Some(0.00031),
    };
    store_model_usage(
        &conn,
        "summary",
        7,
        "deepseek/deepseek-v4.1-flash",
        &usage,
        Some(0.00031),
        false,
    );
    let (cost, estimated, pt, ct): (Option<f64>, i64, i64, i64) = conn
        .query_row(
            "SELECT cost, estimated, prompt_tokens, completion_tokens FROM model_usage WHERE story_id=7",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(cost, Some(0.00031));
    assert_eq!(estimated, 0, "a reported cost is not an estimate");
    assert_eq!((pt, ct), (1200, 80));
    // An estimate row is marked.
    store_model_usage(
        &conn,
        "summary",
        8,
        "m",
        &ModelUsage::default(),
        Some(0.002),
        true,
    );
    let estimated: i64 = conn
        .query_row(
            "SELECT estimated FROM model_usage WHERE story_id=8",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(estimated, 1);
}

#[cfg(feature = "cloud")]
#[test]
fn c05_dedupe_skips_duplicates_and_unchanged_revisions() {
    // C05: one call per story, never per duplicate or unchanged revision.
    // The enqueue path skips stories with a current-revision gist and
    // payloads with an active (or failed-today) job, so a re-run tick and
    // a correction neither double-charge the budget.
    use super::{enqueue_visible_summaries, store_summary};
    use rainbow_store::SCHEMA;
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let thick = "x".repeat(200);
    for i in 1..=2 {
        conn.execute(
            "INSERT INTO stories(url,title,source,topic,body,significance,published) VALUES(?1,'T','TestWire','world',?2,30,100)",
            rusqlite::params![format!("https://ex.com/{i}"), thick],
        )
        .unwrap();
    }
    assert_eq!(
        enqueue_visible_summaries(&conn, 10),
        2,
        "both fresh stories enqueue"
    );
    assert_eq!(
        enqueue_visible_summaries(&conn, 10),
        0,
        "an active job is never double-enqueued"
    );
    // Story 1 gets its current-revision gist; story 2 is corrected to a
    // new revision. Finish the queued jobs first so the same-day cooldown
    // does not mask the skip logic.
    store_summary(&conn, 1, 1, "gist", "extractive", "[]");
    conn.execute("UPDATE stories SET revision=2 WHERE id=2", [])
        .unwrap();
    conn.execute("UPDATE jobs SET status='done'", []).unwrap();
    assert_eq!(
        enqueue_visible_summaries(&conn, 10),
        1,
        "only the stale-revision story is re-enqueued"
    );
    let jobs: i64 = conn
        .query_row("SELECT COUNT(*) FROM jobs WHERE kind='summary'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(
        jobs, 3,
        "one call per story per revision, never per duplicate"
    );
}

// ---- C06: the cloud gist pipeline - fetch, summarize, discard ----

/// C06: a fixture story whose feed body clears the 160-char summary floor,
/// for the pipeline tests. Fictional fixture text only.
#[cfg(feature = "cloud")]
fn c06_fixture_story(conn: &Connection, url: &str) -> super::Story {
    c05_story_with_body(
        conn,
        url,
        "Moon landing anniversary prompts new look at lunar samples",
        "A fictional fixture story about the moon landing anniversary. Researchers describe a fresh analysis of archived lunar samples, and what the new look at the samples could still teach about the early solar system. The review of the archived lunar material continues.",
    )
}

/// C06: the cloud entries the pipeline tests drive: the cloud profile, the
/// summary task on the model strategy, article fetching enabled and the
/// key env var name deliberately absurd so key resolution fails before any
/// transport runs (no network, ever).
#[cfg(feature = "cloud")]
fn c06_cloud_entries() -> Vec<(String, String)> {
    let (entries, unknown) = parse_config(
        "profile = \"cloud\"\n\
         [agent]\nsummary.strategy = \"model\"\n\
         [fetch]\narticles.enabled = \"true\"\n\
         [model]\n\
         summary.endpoint = \"https://openrouter.ai/api/v1\"\n\
         summary.model = \"deepseek/deepseek-v4.1-flash\"\n\
         summary.api_key = \"env:RAINBOW_C06_UNITTEST_KEY_MUST_BE_UNSET\"\n",
    );
    assert!(unknown.is_empty(), "C06 config is known: {unknown:?}");
    entries
}

#[cfg(feature = "cloud")]
#[test]
fn c06_cloud_pipeline_gates_on_the_cloud_profile() {
    // The discard discipline applies only under profile = "cloud" (the
    // cloud binary refuses anything else at startup; the local build with
    // a cloud profile config keeps local behaviour, mirroring C04).
    use super::cloud_pipeline::cloud_profile_active;
    let (cloud, _) = parse_config("profile = \"cloud\"\n");
    assert!(cloud_profile_active(&cloud));
    let (local, _) = parse_config("profile = \"local\"\n");
    assert!(!cloud_profile_active(&local));
    let (bare, _) = parse_config("[ui]\ntheme = \"auto\"\n");
    assert!(!cloud_profile_active(&bare), "absent profile is local");
}

#[cfg(feature = "cloud")]
#[test]
fn c06_optout_domain_matching_is_suffix_not_substring() {
    use super::cloud_pipeline::{ai_optout_domains, domain_is_opted_out};
    let (entries, _) =
        parse_config("[cloud]\nai_optout_domains = \"optout.example, Other.example\"\n");
    let domains = ai_optout_domains(&entries);
    assert_eq!(
        domains,
        vec!["optout.example".to_string(), "other.example".to_string()]
    );
    // Exact host and subdomains match; lookalikes never do.
    assert!(domain_is_opted_out("https://optout.example/a", &domains));
    assert!(domain_is_opted_out(
        "https://www.optout.example/a",
        &domains
    ));
    assert!(domain_is_opted_out(
        "https://deep.sub.optout.example/a",
        &domains
    ));
    assert!(!domain_is_opted_out(
        "https://notoptout.example/a",
        &domains
    ));
    assert!(!domain_is_opted_out(
        "https://optout.example.evil.test/a",
        &domains
    ));
    assert!(!domain_is_opted_out(
        "https://other.example.org/a",
        &domains
    ));
    // An empty list never opts anything out.
    assert!(!domain_is_opted_out("https://optout.example/a", &[]));
}

#[cfg(feature = "cloud")]
#[test]
fn c06_fetch_gist_article_refuses_an_optout_domain_without_network() {
    // The config list is checked before any request: the reason code comes
    // back with no robots lookup, no fetch and nothing stored.
    use super::cloud_pipeline::fetch_gist_article;
    let (mut entries, _) = parse_config("[cloud]\nai_optout_domains = \"optout.example\"\n");
    entries.push(("fetch.articles.enabled".to_string(), "true".to_string()));
    let err = fetch_gist_article("https://optout.example/article", &entries)
        .expect_err("opt-out domains are never fetched");
    assert_eq!(err, "ai_optout_domain");
}

#[cfg(feature = "cloud")]
#[test]
fn c06_cloud_discards_full_text() {
    // C06 acceptance (unit half): a fixture story gets a gist from the
    // fetched text, and once the gist is stored the full body is gone -
    // stories.body emptied, no article_texts row, no article_fts entry.
    // The key-less remote attempt falls back to the extractive gist, so no
    // network is involved; the fetch step is injected (the production
    // closure is the guarded fetch_gist_article).
    use super::cloud_pipeline::{cloud_summary_with_fetch, discard_full_text};
    use rainbow_store::SCHEMA;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let entries = c06_cloud_entries();
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = c06_fixture_story(&conn, "https://fixture.invalid/c06-discard");
    // The fetched full text: richer than the feed body, title keywords in
    // it so the extractive fallback has grounded sentences to pick.
    let fetched = "Officials recount the moon landing anniversary and a new look at the lunar samples. Researchers describe a fresh analysis of archived lunar samples, and what the early solar system analysis could still teach. The review of the archived lunar material continues, and the moon landing record grows.";
    let fetch_count = AtomicUsize::new(0);
    let (gist, model, citations, timeline, _sent) =
        cloud_summary_with_fetch(&conn, &story, &entries, &|_url| {
            fetch_count.fetch_add(1, Ordering::SeqCst);
            Ok(fetched.to_string())
        })
        .expect("a grounded gist from the fetched text");
    assert_eq!(
        fetch_count.load(Ordering::SeqCst),
        1,
        "the text was fetched once"
    );
    assert_eq!(model, "extractive", "key-less remote: extractive gist");
    assert!(!gist.is_empty(), "the gist is served");
    assert!(timeline.is_empty(), "C06 decision: the cloud gist is plain");
    // The job layer commits the gist and the discard in one transaction;
    // drive both here exactly the way run_one_job does.
    super::write_summary(
        &conn,
        story.id,
        story.revision,
        &gist,
        &model,
        &citations,
        &timeline,
        "[]",
    )
    .unwrap();
    assert!(
        citations_json_nonempty(&conn, story.id),
        "the short validated quotes ride along"
    );
    discard_full_text(&conn, story.id).unwrap();
    let body: String = conn
        .query_row("SELECT body FROM stories WHERE id=?1", [story.id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(body, "", "stories.body is emptied after the gist");
    let stored: String = conn
        .query_row(
            "SELECT body FROM story_summaries WHERE story_id=?1",
            [story.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!stored.is_empty(), "only the gist is stored");
    let articles: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM article_texts WHERE story_id=?1",
            [story.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(articles, 0, "no article_texts row survives");
    let fts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM article_fts WHERE rowid=?1",
            [story.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(fts, 0, "the article-text index is cleared too");
    // A legacy stored full text is reused (not re-fetched) and then
    // discarded as well: the cloud never keeps it.
    super::store_article_success(&conn, story.id, &story.url, fetched);
    let refetch_count = AtomicUsize::new(0);
    let (gist2, _model2, _c2, _t2, _s2) = cloud_summary_with_fetch(
        &conn,
        &super::get_story(&conn, story.id).unwrap(),
        &entries,
        &|_url| {
            refetch_count.fetch_add(1, Ordering::SeqCst);
            Err("must not re-fetch".to_string())
        },
    )
    .expect("the legacy stored text grounds the gist");
    assert_eq!(
        refetch_count.load(Ordering::SeqCst),
        0,
        "stored text is reused"
    );
    assert!(!gist2.is_empty(), "the legacy stored text grounds a gist");
    discard_full_text(&conn, story.id).unwrap();
    let articles: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM article_texts WHERE story_id=?1",
            [story.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(articles, 0, "the legacy full text is discarded");
}

/// C06 test helper: does the story's stored gist carry citations?
#[cfg(feature = "cloud")]
fn citations_json_nonempty(conn: &Connection, story_id: i64) -> bool {
    conn.query_row(
        "SELECT citations FROM story_summaries WHERE story_id=?1",
        [story_id],
        |r| r.get::<_, String>(0),
    )
    .is_ok_and(|c| c != "[]")
}

#[cfg(feature = "cloud")]
#[test]
fn c06_optout_source_not_processed() {
    // C06 acceptance (opt-out half): a source in [cloud]
    // ai_optout_domains is never fetched for gist text - the fetch closure
    // must not run at all - and the story's gist is extractive-only,
    // grounded on the feed body; the body is then cleared like every
    // gisted story.
    use super::cloud_pipeline::{cloud_summary_with_fetch, discard_full_text};
    use rainbow_store::SCHEMA;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (entries, unknown) = parse_config(
        "profile = \"cloud\"\n\
         [agent]\nsummary.strategy = \"model\"\n\
         [fetch]\narticles.enabled = \"true\"\n\
         [cloud]\nai_optout_domains = \"optout.example\"\n\
         [model]\n\
         summary.endpoint = \"https://openrouter.ai/api/v1\"\n\
         summary.model = \"deepseek/deepseek-v4.1-flash\"\n\
         summary.api_key = \"env:RAINBOW_C06_UNITTEST_KEY_MUST_BE_UNSET\"\n",
    );
    assert!(
        unknown.is_empty(),
        "C06 opt-out config is known: {unknown:?}"
    );
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let story = c06_fixture_story(&conn, "https://optout.example/story-1");
    let fetched = AtomicBool::new(false);
    let (gist, model, _citations, _timeline, _sent) =
        cloud_summary_with_fetch(&conn, &story, &entries, &|_url| {
            fetched.store(true, Ordering::SeqCst);
            Err("fetch must not run for an opt-out source".to_string())
        })
        .expect("the feed body still grounds an extractive gist");
    assert!(
        !fetched.load(Ordering::SeqCst),
        "the opt-out source was never fetched"
    );
    assert_eq!(model, "extractive", "opt-out sources are extractive-only");
    assert!(!gist.is_empty(), "the extractive gist is served");
    discard_full_text(&conn, story.id).unwrap();
    let body: String = conn
        .query_row("SELECT body FROM stories WHERE id=?1", [story.id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(body, "", "the body is cleared even for opt-out stories");
    // The block reason is a stable code with no article text in it.
    let reason =
        super::cloud_pipeline::gist_fetch_block_reason("https://optout.example/story-1", &entries)
            .expect("blocked");
    assert_eq!(reason, "ai_optout_domain");
}

#[cfg(feature = "cloud")]
#[test]
fn c06_robots_tdm_reservations_block_the_fetch() {
    // robots.txt TDM directives: a known AI agent's Disallow and an
    // AI-looking unknown agent's Disallow (the conservative unclear-
    // reservation rule) both stop the gist fetch; the fetch closure must
    // not run. Seeded cache: the SSRF guard means a local server can never
    // serve robots.txt, so seeding is how the path is proven offline.
    use super::cloud_pipeline::{cloud_summary_with_fetch, gist_fetch_block_reason};
    use rainbow_fetch::robots::robots_cache_seed;
    use rainbow_store::SCHEMA;
    use std::sync::atomic::{AtomicBool, Ordering};
    // Seeded hosts are unique to this test and the cache is never cleared
    // here, so no other test's seeds can be raced away.
    robots_cache_seed("tdm.example", Some("User-agent: GPTBot\nDisallow: /\n"));
    robots_cache_seed(
        "unclear.example",
        Some(
            "User-agent: *\nDisallow: /private\nUser-agent: MysteryAiCrawler/1.0\nDisallow: /articles\n",
        ),
    );
    robots_cache_seed("plain.example", Some("User-agent: *\nDisallow: /private\n"));
    let entries = c06_cloud_entries();
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    // The reason codes are stable and carry no article text.
    assert_eq!(
        gist_fetch_block_reason("https://tdm.example/a", &entries).as_deref(),
        Some("robots_tdm_disallow:gptbot")
    );
    assert_eq!(
        gist_fetch_block_reason("https://unclear.example/a", &entries).as_deref(),
        Some("robots_tdm_unclear:mysteryaicrawler")
    );
    assert_eq!(
        gist_fetch_block_reason("https://plain.example/a", &entries),
        None,
        "ordinary crawl rules are not a TDM reservation"
    );
    for host in ["tdm.example", "unclear.example"] {
        let story = c06_fixture_story(&conn, &format!("https://{host}/story"));
        let fetched = AtomicBool::new(false);
        let (gist, model, _citations, _timeline, _sent) =
            cloud_summary_with_fetch(&conn, &story, &entries, &|_url| {
                fetched.store(true, Ordering::SeqCst);
                Err("fetch must not run for a TDM-reserved source".to_string())
            })
            .expect("the feed body grounds an extractive gist");
        assert!(
            !fetched.load(Ordering::SeqCst),
            "{host}: the reserved source was never fetched"
        );
        assert_eq!(model, "extractive");
        assert!(!gist.is_empty(), "the feed body grounds the gist");
    }
}

#[cfg(feature = "cloud")]
#[test]
fn c06_guarded_fetch_refuses_a_loopback_fixture_server() {
    // The fixture HTTP server half of the C06 tests: a local server serves
    // a fictional article, and the pipeline's fetch must refuse to touch
    // it - the SSRF guard fails closed on loopback/private hosts and is
    // never weakened for the gist pipeline. Zero connections reach the
    // server; the pipeline falls back to the feed body instead.
    use super::cloud_pipeline::fetch_gist_article;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_thread = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            hits_thread.fetch_add(1, Ordering::SeqCst);
            if let Ok(mut stream) = stream {
                let body = "<html><body><p>A fictional fixture article about the river restoration.</p></body></html>";
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                );
                let _ = stream.flush();
            }
        }
    });
    // Let the accept thread come up (it blocks on accept anyway).
    std::thread::sleep(std::time::Duration::from_millis(50));
    let entries = c06_cloud_entries();
    let err = fetch_gist_article(&format!("http://127.0.0.1:{port}/article.html"), &entries)
        .expect_err("the guard refuses loopback, fixture server or not");
    assert!(
        err.contains("private"),
        "refused by the private-IP guard: {err}"
    );
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "the fixture server was never contacted"
    );
}

#[cfg(feature = "cloud")]
#[test]
fn c06_retention_prunes_cloud_stories_per_config() {
    // Retention prunes as configured: the tracked cloud template ships a
    // 30-day window, and the prune cascades to the gist and any stored
    // article text, so the cloud database stays bounded.
    use rainbow_store::SCHEMA;
    let template = include_str!("../../../../data/config.cloud.toml");
    let (entries, _) = parse_config(template);
    assert_eq!(
        super::retention_days(&entries),
        Some(30),
        "the template ships the 30-day window"
    );
    assert!(super::cloud_pipeline::cloud_profile_active(&entries));
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let now = super::now();
    let old = now - 31 * 86_400;
    for (id, published) in [(1, old), (2, now)] {
        conn.execute(
            "INSERT INTO stories(url,title,summary,body,source,topic,published,significance,created)
             VALUES(?1,'Fixture retention story','','A fictional fixture body about the river restoration study.','Fixture Wire (synthetic)','world',?2,3,?2)",
            rusqlite::params![format!("https://fixture.invalid/retention-{id}"), published],
        )
        .unwrap();
        super::store_summary(&conn, id, 1, "a gist", "extractive", "[]");
        super::store_article_success(
            &conn,
            id,
            &format!("https://fixture.invalid/a-{id}"),
            "full text",
        );
    }
    assert_eq!(super::try_prune_old_at(&conn, 30, now).unwrap(), 1);
    let stories: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stories, 1, "only the fresh story survives");
    let summaries: i64 = conn
        .query_row("SELECT COUNT(*) FROM story_summaries", [], |r| r.get(0))
        .unwrap();
    assert_eq!(summaries, 1, "the old gist cascades away");
    let articles: i64 = conn
        .query_row("SELECT COUNT(*) FROM article_texts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(articles, 1, "the old stored text cascades away");
}

// ---- C08: the sealed render cache (cloud-plan.md §3.2) ----

#[cfg(feature = "cloud")]
#[test]
fn c08_cache_is_a_bounded_lru() {
    use super::sealed_cache::{MAX_ENTRIES, SealedCache};
    // Filling past the cap evicts the least recently used entries and
    // holds the cap: the cache is bounded, not a memory leak.
    let cache = SealedCache::new();
    for i in 0..=MAX_ENTRIES {
        cache.put(
            &format!("k{i}"),
            1,
            std::sync::Arc::from("body"),
            format!("\"e{i}\""),
        );
    }
    assert_eq!(cache.len(), MAX_ENTRIES, "the cap holds");
    assert!(!cache.has("k0", 1), "the oldest entry is evicted first");
    assert!(
        cache.has(&format!("k{MAX_ENTRIES}"), 1),
        "the newest entry stays"
    );
    // A touch rescues an entry: the touched page survives the flood,
    // the untouched older one is evicted.
    let cache = SealedCache::new();
    cache.put("a", 1, std::sync::Arc::from("body"), "\"ea\"".to_string());
    cache.put("b", 1, std::sync::Arc::from("body"), "\"eb\"".to_string());
    assert!(cache.get("a", 1).is_some(), "a is sealed");
    for i in 2..=MAX_ENTRIES {
        cache.put(
            &format!("k{i}"),
            1,
            std::sync::Arc::from("body"),
            format!("\"e{i}\""),
        );
    }
    assert!(cache.has("a", 1), "the touched entry survives");
    assert!(!cache.has("b", 1), "the untouched older entry is evicted");
    // The exact bytes come back out under the key.
    let (body, etag) = cache.get("a", 1).expect("a is still sealed");
    assert_eq!(&*body, "body");
    assert_eq!(etag, "\"ea\"");
}

#[cfg(feature = "cloud")]
#[test]
fn c08_cache_clears_on_window_rollover() {
    use super::sealed_cache::SealedCache;
    let cache = SealedCache::new();
    cache.put("old", 5, std::sync::Arc::from("body"), "\"e5\"".to_string());
    assert!(cache.has("old", 5));
    // A new window clears the old one: only the current window's entries
    // can ever be served again (the card's "clear on window").
    cache.put(
        "new",
        6,
        std::sync::Arc::from("body2"),
        "\"e6\"".to_string(),
    );
    assert_eq!(cache.len(), 1, "the old window is cleared");
    assert!(!cache.has("old", 5));
    assert!(cache.has("new", 6));
    // A stale-window get is a miss even for a held key.
    assert!(cache.get("new", 5).is_none(), "wrong window is a miss");
}

#[cfg(feature = "cloud")]
#[test]
fn c08_window_clock_is_constant_within_the_window() {
    use super::sealed_cache::{DEFAULT_WINDOW_SECS, window_for, window_secs};
    // The render clock is the window's start instant: every relative
    // time on a page sealed in the window renders from it, so the bytes
    // are identical for every visitor in the window.
    let w = window_for(1_760_000_123, 300);
    assert_eq!(w.secs, 300);
    assert_eq!(w.clock % 300, 0, "the clock is a window boundary");
    assert!(
        1_760_000_123 - w.clock < 300,
        "the clock is inside the window"
    );
    assert_eq!(
        window_for(w.clock, 300).index,
        w.index,
        "the window start is in its own window"
    );
    // The next window rotates: a new index and a later clock.
    let next = window_for(w.clock + 300, 300);
    assert_eq!(next.index, w.index + 1);
    assert_eq!(next.clock, w.clock + 300);
    // The config knob is consumed, with the plan default and a positive
    // clamp (C07 refuses malformed values at validate/startup; the read
    // path still clamps).
    let (entries, _) = parse_config("profile = \"cloud\"\n[cloud]\ncache_window_secs = \"60\"\n");
    assert_eq!(window_secs(&entries), 60);
    let (entries, _) = parse_config("profile = \"cloud\"\n");
    assert_eq!(window_secs(&entries), DEFAULT_WINDOW_SECS);
    let (entries, _) = parse_config("profile = \"cloud\"\n[cloud]\ncache_window_secs = \"0\"\n");
    assert_eq!(
        window_secs(&entries),
        DEFAULT_WINDOW_SECS,
        "non-positive clamps to the default"
    );
}

#[cfg(feature = "cloud")]
#[test]
fn c08_feed_fingerprint_tracks_ingest_and_gists() {
    use super::sealed_cache::feed_fingerprint;
    use rainbow_store::SCHEMA;
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    let base = feed_fingerprint(&conn);
    // A new story rotates the key: the "refresh on new ingest" path.
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('https://fixture.invalid/fp-1','Fixture fingerprint story','','','Fixture Wire (synthetic)','science','en',1760000000,3,1,1,0,0)",
        [],
    )
    .unwrap();
    let after_ingest = feed_fingerprint(&conn);
    assert_ne!(base, after_ingest, "a new story changes the fingerprint");
    // The C06 gist commit (and the discard in the same transaction)
    // rotates it too.
    super::store_summary(&conn, 1, 1, "a fixture gist", "extractive", "[]");
    let after_gist = feed_fingerprint(&conn);
    assert_ne!(
        after_ingest, after_gist,
        "a gist commit changes the fingerprint"
    );
    // A revision bump rotates it.
    conn.execute("UPDATE stories SET revision=2 WHERE id=1", [])
        .unwrap();
    assert_ne!(
        after_gist,
        feed_fingerprint(&conn),
        "a revision bump changes the fingerprint"
    );
}

#[cfg(feature = "cloud")]
#[test]
fn c08_story_seals_only_after_gist_and_discard() {
    use super::sealed_cache::story_fingerprint;
    use rainbow_store::SCHEMA;
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created)
         VALUES('https://fixture.invalid/seal-1','Fixture seal story','','A fictional fixture body that has not been discarded yet.','Fixture Wire (synthetic)','science','en',1760000000,3,1,1,0,0)",
        [],
    )
    .unwrap();
    let story = super::get_story(&conn, 1).unwrap();
    // Pre-gist (the body is still stored): not sealable - sealed bytes
    // must never carry a pre-gist body snapshot (C06 follow-up).
    assert!(
        story_fingerprint(&conn, &story).is_none(),
        "body present: unsealed"
    );
    // The C06 discard transaction: gist stored AND body cleared.
    super::store_summary(&conn, 1, 1, "a fixture gist", "extractive", "[]");
    conn.execute("UPDATE stories SET body='' WHERE id=1", [])
        .unwrap();
    let sealed = super::get_story(&conn, 1).unwrap();
    let fp = story_fingerprint(&conn, &sealed).expect("sealed after gist+discard");
    // Per story revision (plan §3.2): a revision bump orphans the gist
    // until the next pipeline run, so the page unseals again.
    conn.execute("UPDATE stories SET revision=2 WHERE id=1", [])
        .unwrap();
    let bumped = super::get_story(&conn, 1).unwrap();
    assert!(
        story_fingerprint(&conn, &bumped).is_none(),
        "a new revision awaits its gist"
    );
    // A gist change rotates the fingerprint even at the same revision.
    conn.execute("UPDATE stories SET revision=1 WHERE id=1", [])
        .unwrap();
    super::store_summary(&conn, 1, 1, "a different fixture gist", "extractive", "[]");
    let registed = super::get_story(&conn, 1).unwrap();
    let fp2 = story_fingerprint(&conn, &registed).expect("sealed again");
    assert_ne!(fp, fp2, "a gist change rotates the key");
}

#[cfg(feature = "cloud")]
#[test]
fn c08_etag_is_the_strong_hash_of_the_bytes() {
    // The ETag is the strong hash of the exact bytes served (plan §3.2),
    // quoted per HTTP semantics.
    let body = "<!doctype html>fixture sealed page";
    let etag = super::sealed_cache::etag_for(body);
    assert_eq!(etag, format!("\"{}\"", super::auth::sha256_hex(body)));
    // If-None-Match matching: one candidate of a list, the wildcard, or
    // the exact value; a mismatch never matches.
    assert!(super::sealed_cache::if_none_match_matches(&etag, &etag));
    assert!(super::sealed_cache::if_none_match_matches(
        &format!("\"deadbeef\", {etag}"),
        &etag
    ));
    assert!(super::sealed_cache::if_none_match_matches("*", &etag));
    assert!(!super::sealed_cache::if_none_match_matches(
        "\"deadbeef\"",
        &etag
    ));
}

// ---- C09: the read-only HTTP boundary ----

#[test]
fn c09_security_headers_split_by_build() {
    // C09: the cloud build carries the full public-boundary header set on
    // every response (the constants are static, so the sealed pages keep
    // their byte-identity); the local build stays byte-identical to
    // before C09.
    #[cfg(feature = "cloud")]
    {
        let h = super::SECURITY_HEADERS;
        assert!(
            h.contains("Strict-Transport-Security: max-age=31536000; includeSubDomains"),
            "{h}"
        );
        assert!(h.contains("Cross-Origin-Opener-Policy: same-origin"), "{h}");
        assert!(
            h.contains("Cross-Origin-Resource-Policy: same-origin"),
            "{h}"
        );
        assert!(h.contains("frame-ancestors 'none'"), "{h}");
        assert!(h.contains("form-action 'self'"), "{h}");
        assert!(
            h.contains("camera=(), microphone=(), geolocation=()"),
            "{h}"
        );
        assert!(!h.contains("unsafe-inline"), "{h}");
    }
    #[cfg(not(feature = "cloud"))]
    {
        // The local header block is pinned byte for byte: C09 is a
        // cloud-only change.
        assert_eq!(
            super::SECURITY_HEADERS,
            "Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nPermissions-Policy: camera=(), microphone=(), geolocation=()\r\n"
        );
    }
}

#[cfg(feature = "cloud")]
#[test]
fn c09_cloud_error_pages_carry_no_traces() {
    // C09: the custom 405/500 page shell is a fixed heading, one plain
    // sentence and the way back - no stack trace, no path, no internals.
    for body in [
        super::cloud_error_page("Method not allowed", "read-only fixture message"),
        super::cloud_error_page("Server error", "not processed fixture message"),
        super::cloud_error_page("Too many requests", "wait fixture message"),
    ] {
        for banned in [
            "panic",
            ".rs",
            "/home",
            "stack",
            "thread '",
            "RUST_BACKTRACE",
        ] {
            assert!(
                !body.contains(banned),
                "the error page must not carry {banned}"
            );
        }
        assert!(body.contains("Back to the feed"), "the way back is there");
    }
}

// ---- C12: the About/Privacy pages, the brand and the footer ----

#[test]
fn c12_page_shell_brand_split_by_build() {
    // C12 (owner decision 2027-01-01): the cloud build renders the public
    // brand Meadow News in its titles, header and footer; the local build
    // keeps the Rainbow brand and the local shell (no footer) byte-for-byte
    // as before. Code identifiers stay `rainbow` everywhere.
    let html = crate::page("T", "x");
    #[cfg(feature = "cloud")]
    {
        assert!(html.contains("<title>T · Meadow News</title>"), "{html}");
        assert!(
            html.contains("<a class=\"brand\" href=\"/feed\">Meadow News</a>"),
            "the cloud header carries the public brand"
        );
        let start = html
            .find("<footer class=\"site-foot\">")
            .expect("cloud footer");
        let end = html[start..]
            .find("</footer>")
            .map(|e| start + e + "</footer>".len())
            .expect("footer closed");
        assert_eq!(
            &html[start..end],
            "<footer class=\"site-foot\"><p class=\"foot-brand\">Meadow News: a free, anonymous news feed of short gists with links to the publishers.</p><p class=\"foot-links\"><a href=\"/about\">About</a><a href=\"/privacy\">Privacy</a></p></footer>"
        );
    }
    #[cfg(not(feature = "cloud"))]
    {
        assert!(html.contains("<title>T · Rainbow</title>"), "{html}");
        assert!(
            html.contains("<a class=\"brand\" href=\"/feed\">Rainbow</a>"),
            "the local header keeps the Rainbow brand"
        );
        assert!(
            !html.contains("<footer"),
            "the local shell carries no footer"
        );
        assert!(
            !html.contains("Meadow"),
            "the local build never renders the cloud brand"
        );
    }
}

#[cfg(feature = "cloud")]
#[test]
fn c12_about_page_renders_the_required_sections() {
    // C12: the /about page carries every section the card names, with the
    // configured links as plain hrefs and the canonical from base_url.
    let links = super::CloudSiteLinks {
        base: Some("https://base.invalid/".to_string()),
        contact: Some("https://contact.invalid/opt-out".to_string()),
        download: Some("https://download.invalid/releases".to_string()),
    };
    let html = super::about_html(&links);
    // Philosophy, in plain words (adapted from docs/philosophy.md).
    assert!(html.contains("About Meadow News"), "the branded heading");
    assert!(html.contains("What this is"), "the what-is section");
    assert!(
        html.contains("understand the world somewhat better"),
        "the promise, adapted"
    );
    // The gist method, honest to the C06 pipeline.
    assert!(
        html.contains("How a gist is made"),
        "the gist-method section"
    );
    assert!(html.contains("grounded in that text"), "grounding stated");
    assert!(
        html.contains("full article text is discarded"),
        "discard stated"
    );
    assert!(html.contains("extractive summary"), "fallback stated");
    assert!(
        html.contains("opts out of text and data mining"),
        "TDM opt-outs"
    );
    // The privacy promises the posture actually implements.
    assert!(html.contains("What we never do"), "the never-do section");
    for promise in [
        "No accounts, no cookies, no tracking and no analytics scripts.",
        "No article images and no full article text, ever.",
        "No ads, no paid tier and no sponsored placement.",
    ] {
        assert!(html.contains(promise), "the promise: {promise}");
    }
    assert!(html.contains("Privacy, plainly"), "the privacy summary");
    assert!(
        html.contains("href=\"/privacy\""),
        "the privacy page linked"
    );
    // Sources and attribution.
    assert!(
        html.contains("Sources and attribution"),
        "the attribution section"
    );
    assert!(html.contains("links to the original article"), "links out");
    // The configured links.
    assert!(
        html.contains("href=\"https://download.invalid/releases\""),
        "the download link"
    );
    assert!(
        html.contains("href=\"https://contact.invalid/opt-out\""),
        "the contact link"
    );
    assert!(html.contains("Opt-out and takedown"), "the contact section");
    // The canonical link, from base_url with its trailing slash trimmed.
    assert!(
        html.contains("<link rel=\"canonical\" href=\"https://base.invalid/about\">"),
        "the canonical link"
    );
    // No third-party resources or scripts anywhere on the page.
    assert!(!html.contains("<script src=\"http"), "no external scripts");
    assert!(!html.contains("<img"), "no images on the page");
}

#[cfg(feature = "cloud")]
#[test]
fn c12_about_placeholders_when_links_unset() {
    // C12: unset config links render plainly-marked placeholders, never a
    // dead link and never an address baked into the code.
    let html = super::about_html(&super::CloudSiteLinks::default());
    assert!(
        html.contains("the first release is not out yet"),
        "the download placeholder"
    );
    assert!(
        html.contains("the opt-out and takedown contact address is being set up"),
        "the contact placeholder"
    );
    assert!(
        !html.contains("https://"),
        "no external URL at all while unset"
    );
    assert!(
        !html.contains("rel=\"canonical\""),
        "no canonical without base_url"
    );
    // The privacy page carries the same contact placeholder discipline.
    let privacy = super::privacy_html(&super::CloudSiteLinks::default());
    assert!(privacy.contains("the opt-out and takedown contact address is being set up"));
    assert!(!privacy.contains("https://"), "no external URL while unset");
}

#[cfg(feature = "cloud")]
#[test]
fn c12_privacy_page_states_the_collection_posture() {
    // C12: the /privacy page states exactly what the code does - no
    // personal data, aggregate operational counts kept ~14 days (C11),
    // full text discarded (C06), GET/HEAD only and rate-limited (C09) -
    // and never claims to speak for browsers or networks.
    let links = super::CloudSiteLinks {
        base: Some("https://base.invalid".to_string()),
        contact: Some("mailto:contact@example.invalid".to_string()),
        download: None,
    };
    let html = super::privacy_html(&links);
    assert!(
        html.contains("<title>Privacy · Meadow News</title>"),
        "{html}"
    );
    assert!(
        html.contains("collects no personal data"),
        "the headline claim"
    );
    assert!(
        html.contains("about 14 days"),
        "the honest retention window (C11)"
    );
    assert!(
        html.contains("No IP addresses are logged"),
        "the log posture"
    );
    assert!(
        html.contains("fetched only to write a gist"),
        "the discard rule"
    );
    assert!(html.contains("GET and HEAD requests"), "the read-only rule");
    assert!(
        html.contains("This page describes the service"),
        "the scope honesty"
    );
    assert!(
        html.contains("href=\"mailto:contact@example.invalid\""),
        "the contact link"
    );
    assert!(
        html.contains("<link rel=\"canonical\" href=\"https://base.invalid/privacy\">"),
        "the canonical link"
    );
    assert!(!html.contains("<img"), "no images on the page");
}
