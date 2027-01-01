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
    let html = crate::render::cloud_topics_html(&conn);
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
    let html = crate::render::cloud_topics_html(&conn);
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
