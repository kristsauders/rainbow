//! Rainbow CLI: init, serve, ingest, doctor, backup, restore, ask.
//! Working v1 (local release profile): std-only HTTP server, rusqlite store,
//! RSS/Atom/JSON-Feed ingest with SSRF guard, deterministic sealed feed,
//! Reading + Index layouts, System/Light/Dark, search, saved, Why,
//! extractive Ask/Research, browser read-aloud. No model required.
#[allow(unused_imports)]
use rainbow_config::{
    config_value, ingest_limits_from, parse_config, redact_secret, scheduler_config,
    ui_defaults_from,
};
#[allow(unused_imports)]
use rainbow_core::{
    Figure, MONTHS, Story, cdata, content_keywords, days_from_civil, decode, decode_numeric, esc,
    esc_js, esc_md, fnv, keywords, parse_date, plain_text, split_blocks, strip_tags, tag_inner,
    truncate_lead, truncate_words,
};
#[allow(unused_imports)]
use rainbow_enrich::{enrich_figures, extract_figures, figures_from};
#[allow(unused_imports)]
use rainbow_extract::{
    extract_article, is_boilerplate_paragraph, parse_feed, score_significance, strip_html_block,
};
#[allow(unused_imports)]
use rainbow_fetch::{
    FetchError, FetchOutcome, MAX_REDIRECTS, check_url, decide_conditional, fetch_conditional,
    fetch_hop_by_hop, fetch_url, header_value, is_private_ip, parse_http_target, resolve_location,
    resolve_public_target, unique_temp_header,
};
#[allow(unused_imports)]
use rainbow_intel::{
    build_report, compare_reports, detect_trends, percentile, recorded_response, score_case,
};
#[allow(unused_imports)]
use rainbow_llm::{
    call_with_retries, chat_completion, effective_strategy, endpoint_host_port, is_local_endpoint,
    prompt_for, provider_available, provider_for, providers_from_config, strategy_for,
};
#[allow(unused_imports)]
use rainbow_store::{
    SCHEMA, SCHEMA_VERSION, bound_story_revisions, cleanup_stored_text, ensure_indexes,
    insert_story, migrate,
};
mod visit;
use visit::{
    active_visit, anchor_page, changed_since_read, ensure_visit, mark_read, mark_seen, read_map,
    unseen_stories, visit_head_ids, visit_page_ids, visit_since,
};
#[cfg(test)]
use visit::{start_visit, unseen_ids};

use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// H7: Rust ignores SIGPIPE at startup, so writing to a closed pipe
/// (`rainbow doctor | grep -q ...`, `| head -1`) panics with "failed
/// printing to stdout". Long-output commands write through this macro
/// instead: a closed pipe exits quietly, like any normal Unix tool; any
/// other write error is reported. Same syntax as `println!`.
macro_rules! out_line {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        if let Err(e) = writeln!(out, $($arg)*) {
            if e.kind() == std::io::ErrorKind::BrokenPipe {
                std::process::exit(0);
            }
            eprintln!("output failed: {e}");
            std::process::exit(1);
        }
    }};
}

const PAGE_SIZE: usize = 20;
// T05: bounded HTTP intake. Lines above these limits are rejected before
// the reader can buffer them; connections are capped and timed out.
const MAX_LINE_BYTES: usize = 8192;
const MAX_HEADERS: usize = 100;
const MAX_CONNECTIONS: usize = 64;
thread_local! {
    static HEAD_ONLY: Cell<bool> = const { Cell::new(false) };
}
fn head_only() -> bool {
    HEAD_ONLY.with(Cell::get)
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .try_into()
        .unwrap_or(i64::MAX)
}
#[allow(dead_code)]
/// W01 clock seam: all timestamps go through `now()` so tests can pin time.
struct SystemClock;
#[allow(dead_code)]
impl SystemClock {
    fn now() -> i64 {
        now()
    }
}
#[allow(dead_code)]
/// Distinct typed IDs (W01): a story id is never a source id.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct StoryId(i64);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
struct SourceId(i64);
#[allow(dead_code)]
/// Domain-agnostic subject reference: kind distinguishes news/test domains.
#[derive(Clone, PartialEq, Eq, Debug)]
struct SubjectRef {
    kind: &'static str,
    id: i64,
}
#[allow(dead_code)]
impl SubjectRef {
    fn story(id: i64) -> Self {
        Self {
            kind: "news.story",
            id,
        }
    }
    fn new(kind: &'static str, id: i64, _domain: &str) -> Self {
        Self { kind, id }
    }
}
fn data_dir() -> PathBuf {
    std::env::var("RAINBOW_HOME").map_or_else(|_| PathBuf::from("data"), PathBuf::from)
}
fn db_path() -> PathBuf {
    data_dir().join("rainbow.sqlite3")
}
fn err_exit(msg: &str) -> ! {
    eprintln!("rainbow: {msg}");
    std::process::exit(1)
}

fn open_db() -> Connection {
    let p = db_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn =
        Connection::open(&p).unwrap_or_else(|e| err_exit(&format!("open db {}: {e}", p.display())));
    let _ = conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;",
    );
    if migrate(&p, &conn).is_err() {
        err_exit("migration failed; previous DB preserved as .pre-migration backup");
    }
    conn
}
fn get_story(conn: &Connection, id: i64) -> Option<Story> {
    conn.query_row("SELECT id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected FROM stories WHERE id=?1", [id], |r| Ok(Story { id: r.get(0)?, url: r.get(1)?, title: r.get(2)?, summary: r.get(3)?, body: r.get(4)?, source: r.get(5)?, topic: r.get(6)?, lang: r.get(7)?, published: r.get(8)?, significance: r.get(9)?, independent: r.get(10)?, revision: r.get(11)?, corrected: r.get::<usize, i64>(12).unwrap_or(0) != 0 })).ok()
}

// ---- fetch guard ----

// Kept for the existing fetch policy interface; fetch paths also pin the
// resolved public IP with `resolve_public_target` so a second DNS answer
// cannot rebind curl to a private address.

/// - logged: every navigation attempt is recorded in `browser_log`.
fn record_source_health(
    conn: &Connection,
    url: &str,
    status: &str,
    etag: &str,
    last_modified: &str,
) {
    let now = SystemClock::now();
    let healthy = status == "ok" || status == "not-modified";
    if healthy {
        let _ = conn.execute(
            "UPDATE sources SET last_checked=?1, last_status=?2, etag=CASE WHEN ?3<>'' THEN ?3 ELSE etag END, last_modified=CASE WHEN ?4<>'' THEN ?4 ELSE last_modified END, next_retry=0, fail_count=0 WHERE url=?5",
            params![now, status, etag, last_modified, url]);
    } else {
        // T21: exponential backoff capped at one hour.
        let _ = conn.execute(
            "UPDATE sources SET last_checked=?1, last_status=?2, etag=CASE WHEN ?3<>'' THEN ?3 ELSE etag END, last_modified=CASE WHEN ?4<>'' THEN ?4 ELSE last_modified END, fail_count=fail_count+1, next_retry=?1 + CASE WHEN fail_count<1 THEN 300 WHEN fail_count=1 THEN 600 WHEN fail_count=2 THEN 1200 WHEN fail_count=3 THEN 2400 ELSE 3600 END WHERE url=?5",
            params![now, status, etag, last_modified, url]);
    }
}

/// R01: anonymous browser harvesting (architecture §6). Every denial is
/// final: there is no fallback to another fetch path, because silently
/// switching paths would hide a refusal the owner is entitled to see.
/// - opt-in: off unless `fetch.browser.enabled = true`
/// - no credentials: URLs with userinfo are refused, nothing is submitted
fn browser_policy(entries: &[(String, String)], url: &str) -> Result<String, String> {
    let enabled = entries
        .iter()
        .any(|(k, v)| k == "fetch.browser.enabled" && v == "true");
    if !enabled {
        return Err(
            "browser harvesting is off by default (opt-in via fetch.browser.enabled)".into(),
        );
    }
    let u = url.trim();
    let rest = u
        .strip_prefix("http://")
        .or_else(|| u.strip_prefix("https://"))
        .ok_or("only http/https URLs")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("credentials in URLs are never sent".into());
    }
    // Same SSRF guard as every other fetch path.
    check_url(u)?;
    let host = authority.split(':').next().unwrap_or("");
    let allow = entries
        .iter()
        .find(|(k, _)| k == "fetch.browser.allow")
        .map_or_default(|(_, v)| v.clone());
    let allowed = allow.split(',').any(|a| {
        let a = a.trim().trim_start_matches('.');
        !a.is_empty() && (host == a || host.ends_with(&format!(".{a}")))
    });
    if !allowed {
        return Err(format!("{host} is not in fetch.browser.allow"));
    }
    let proxy = entries
        .iter()
        .find(|(k, _)| k == "fetch.browser.proxy")
        .map(|(_, v)| v.clone())
        .ok_or("browser harvesting requires fetch.browser.proxy")?;
    if !(proxy.starts_with("http://") || proxy.starts_with("https://")) {
        return Err("fetch.browser.proxy must be an http(s) URL".into());
    }
    Ok(proxy)
}

fn browser_binary() -> Option<String> {
    [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
    ]
    .into_iter()
    .find(|bin| {
        Command::new(bin)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    })
    .map(str::to_string)
}

/// One anonymous navigation in a throwaway profile through the
/// configured proxy. Returns the rendered text or an error; never
/// falls back to curl or any other path.
fn browser_fetch(
    conn: &Connection,
    entries: &[(String, String)],
    url: &str,
) -> Result<String, String> {
    let proxy = browser_policy(entries, url)?;
    let Some(bin) = browser_binary() else {
        return Err(
            "no chromium/google-chrome binary found; browser harvesting unavailable (no fallback)"
                .into(),
        );
    };
    let profile = std::env::temp_dir().join(format!("rb-browser-{}-{}", std::process::id(), now()));
    let _ = std::fs::create_dir_all(&profile);
    let _ = conn.execute(
        "INSERT INTO browser_log(url,ok,created) VALUES(?1,0,?2)",
        params![url, now()],
    );
    let log_id = conn.last_insert_rowid();
    let out = Command::new(bin)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-background-networking",
            "--disable-sync",
            "--virtual-time-budget=15000",
            &format!("--user-data-dir={}", profile.to_string_lossy()),
            &format!("--proxy-server={proxy}"),
            "--dump-dom",
            url,
        ])
        .output();
    let _ = std::fs::remove_dir_all(&profile);
    let out = out.map_err(|e| format!("browser navigation failed: {e}; no fallback"))?;
    let ok = out.status.success() && !out.stdout.is_empty();
    let _ = conn.execute(
        "UPDATE browser_log SET ok=?2 WHERE id=?1",
        params![log_id, i64::from(ok)],
    );
    if !ok {
        return Err(format!(
            "browser navigation failed (exit {:?}); no fallback",
            out.status.code()
        ));
    }
    Ok(strip_tags(&String::from_utf8_lossy(&out.stdout)))
}

fn cmd_browse(args: &[String]) {
    let Some(url) = args.first() else {
        eprintln!("usage: rainbow browse <url>   # anonymous, opt-in, allow-listed only");
        std::process::exit(2);
    };
    let conn = open_db();
    match browser_fetch(&conn, &config_entries(), url) {
        Ok(text) => println!("{}", text.chars().take(2000).collect::<String>()),
        Err(e) => err_exit(&e),
    }
}

/// I05: baseline feed order. Major events lead regardless of taste;
/// significance-0 filler is admitted only when the corpus is too thin
/// (< 5 substantive stories); the first ten slots keep >= 3 topics when
/// the corpus has them, so one topic cannot crowd out diversity.
/// L01: explicit preferences dominate; learned deltas come only
/// from >= 3 feedback signals on a topic and are clamped to
/// -3..=3 (explicit weights to -5..=5). Skipping/impressions
/// record nothing, so absence of signal changes nothing.
fn topic_delta(conn: &Connection, topic: &str) -> i64 {
    if let Ok(w) = conn.query_row(
        "SELECT weight FROM preferences WHERE topic=?1",
        [topic],
        |r| r.get::<_, i64>(0),
    ) {
        return w.clamp(-5, 5);
    }
    let Ok((useful, negative)) = conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN kind IN ('useful','worth-it') THEN 1 ELSE 0 END),0), \
         COALESCE(SUM(CASE WHEN kind IN ('not-useful','too-many','not-worth-it') THEN 1 ELSE 0 END),0) \
         FROM feedback JOIN stories ON stories.id=feedback.story_id WHERE stories.topic=?1",
        [topic],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    ) else {
        return 0;
    };
    if useful + negative < 3 {
        return 0;
    }
    (useful - negative).clamp(-3, 3)
}

fn set_preference(conn: &Connection, topic: &str, weight: i64) {
    let prev = conn
        .query_row(
            "SELECT weight FROM preferences WHERE topic=?1",
            [topic],
            |r| r.get::<_, i64>(0),
        )
        .ok()
        .map_or_default(|w| w.to_string());
    let version: i64 = conn
        .query_row("SELECT COALESCE(MAX(version),0)+1 FROM diary", [], |r| {
            r.get(0)
        })
        .unwrap_or(1);
    let _ = conn.execute(
        "INSERT OR REPLACE INTO preferences(topic,weight,updated) VALUES(?1,?2,?3)",
        params![topic, weight.clamp(-5, 5), now()],
    );
    let _ = conn.execute(
        "INSERT INTO diary(version,kind,topic,prev,new,text,created) VALUES(?1,'preference',?2,?3,?4,?5,?6)",
        params![version, topic, prev, weight.clamp(-5, 5).to_string(), format!("Preference: {topic} weight {}", weight.clamp(-5, 5)), now()],
    );
}

/// Undo a diary decision: restores the previous explicit value
/// (or removes it) without touching other explicit preferences.
fn undo_diary(conn: &Connection, id: i64) -> bool {
    let Ok((kind, topic, prev, undone)) = conn.query_row(
        "SELECT kind,topic,prev,undone FROM diary WHERE id=?1",
        [id],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        },
    ) else {
        return false;
    };
    if undone != 0 || kind != "preference" || topic.is_empty() {
        return false;
    }
    if prev.is_empty() {
        let _ = conn.execute("DELETE FROM preferences WHERE topic=?1", [topic]);
    } else if let Ok(w) = prev.parse::<i64>() {
        let _ = conn.execute(
            "INSERT OR REPLACE INTO preferences(topic,weight,updated) VALUES(?1,?2,?3)",
            params![topic, w, now()],
        );
    }
    let _ = conn.execute("UPDATE diary SET undone=1 WHERE id=?1", [id]);
    true
}

/// R02 (learning §3): bounded Tuner experiments. One variation is
/// live at a time; it must win on the frozen fixture yardstick *and*
/// on recent explicit signals, without failing any fixture. After two
/// weeks it is kept or undone; until then nothing changes. Missing
/// data proves nothing, so the policy stays exactly as it was.
fn start_experiment(conn: &Connection, topic: &str, delta: i64, when: i64) -> Result<i64, String> {
    let live: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM experiments WHERE state='live'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if live > 0 {
        return Err("an experiment is already live; only one change at a time".into());
    }
    if topic.is_empty()
        || !topic
            .chars()
            .all(|c| c.is_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return Err("topic must be a simple token".into());
    }
    let delta = delta.clamp(-2, 2); // bounded: small variations only
    conn.execute(
        "INSERT INTO experiments(topic,delta,started,created) VALUES(?1,?2,?3,?3)",
        params![topic, delta, when],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    let _ = conn.execute(
        "INSERT INTO diary(version,kind,topic,prev,new,text,created) VALUES((SELECT COALESCE(MAX(version),0)+1 FROM diary),'experiment',?1,'',?2,?3,?3)",
        params![topic, delta.to_string(), format!("Experiment: boost {topic} by {delta} for two weeks; kept only if it wins on frozen days and recent signals")],
    );
    Ok(id)
}

/// The boost currently in effect: live or kept experiments only.
fn live_boost(conn: &Connection, topic: &str) -> i64 {
    conn.query_row(
        "SELECT delta FROM experiments WHERE state IN ('live','kept') AND topic=?1",
        [topic],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
}

/// Learned delta plus any live experiment boost, still clamped to
/// -5..=5 so a major event can never be pushed below lesser news
/// (learning §4).
fn topic_delta_live(conn: &Connection, topic: &str) -> i64 {
    (topic_delta(conn, topic) + live_boost(conn, topic)).clamp(-5, 5)
}

/// Learned deltas per topic, computed once per call. The sort
/// comparators used to call `topic_delta_live` per comparison (each a
/// few DB queries), so a 1.6k-story store paid ~34k queries per topic
/// page (~1.9s, measured 2026-12-30); one query per distinct topic
/// instead. Ordering is unchanged: the same delta values feed the same
/// comparator.
fn topic_deltas(conn: &Connection) -> std::collections::HashMap<String, i64> {
    let mut out = std::collections::HashMap::new();
    if let Ok(mut st) = conn.prepare("SELECT DISTINCT topic FROM stories") {
        let topics: Vec<String> = st
            .query_map([], |r| r.get::<_, String>(0))
            .map_or_default(|it| it.filter_map(Result::ok).collect());
        for t in topics {
            let delta = topic_delta_live(conn, &t);
            out.insert(t, delta);
        }
    }
    out
}

/// R02: the frozen yardstick (learning §6). Fixture stories rank
/// under control and under the variation; the variation fails the
/// fixture if any control top-10 story drops out of the top 10.
/// No fixtures means no yardstick: nothing can be proven.
fn frozen_day_check(conn: &Connection, topic: &str, delta: i64) -> bool {
    let fixtures: Vec<Story> = load_stories_sorted(conn)
        .into_iter()
        .filter(|s| s.source == "Fixture Wire (synthetic)")
        .collect();
    if fixtures.is_empty() {
        return false;
    }
    let control: Vec<i64> = feed_order(fixtures.clone())
        .iter()
        .take(10)
        .map(|s| s.id)
        .collect();
    let tuned = feed_order_with(fixtures, |t| if t == topic { delta } else { 0 });
    let tuned_ids: std::collections::HashSet<i64> = tuned.iter().take(10).map(|s| s.id).collect();
    control.iter().all(|id| tuned_ids.contains(id))
}

/// Recent explicit signals on a topic (last two weeks). `None` only
/// on a query failure; an absent topic yields (0, 0), which proves
/// nothing either way.
fn recent_signals(conn: &Connection, topic: &str, when: i64) -> Option<(i64, i64)> {
    conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN kind IN ('useful','worth-it') THEN 1 ELSE 0 END),0), \
         COALESCE(SUM(CASE WHEN kind IN ('not-useful','too-many','not-worth-it') THEN 1 ELSE 0 END),0) \
         FROM feedback JOIN stories ON stories.id=feedback.story_id \
         WHERE stories.topic=?1 AND feedback.created>=?2",
        params![topic, when - 14 * 86_400],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )
    .ok()
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Win,
    Loss,
    Inconclusive,
}

fn evaluate_experiment(conn: &Connection, id: i64, when: i64) -> Result<Verdict, String> {
    let Ok((topic, delta)) = conn.query_row(
        "SELECT topic,delta FROM experiments WHERE id=?1",
        [id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
    ) else {
        return Err(format!("no experiment {id}"));
    };
    if !frozen_day_check(conn, &topic, delta) {
        return Ok(Verdict::Inconclusive);
    }
    match recent_signals(conn, &topic, when) {
        None | Some((0, 0)) => Ok(Verdict::Inconclusive),
        Some((pos, neg)) if pos + neg >= 3 && pos > neg => Ok(Verdict::Win),
        Some(_) => Ok(Verdict::Loss),
    }
}

/// Two-week finalize: kept only on a clear win, otherwise undone.
/// Before two weeks the experiment keeps running; nothing changes.
fn finalize_experiment(conn: &Connection, id: i64, when: i64) -> Result<String, String> {
    let Ok((state, started)) = conn.query_row(
        "SELECT state,started FROM experiments WHERE id=?1",
        [id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
    ) else {
        return Err(format!("no experiment {id}"));
    };
    if state != "live" {
        return Ok(format!("experiment {id} is {state}"));
    }
    if when - started < 14 * 86_400 {
        return Ok(format!("experiment {id} still running (two-week window)"));
    }
    if evaluate_experiment(conn, id, when)? == Verdict::Win {
        conn.execute(
            "UPDATE experiments SET state='kept', evaluated=?2 WHERE id=?1",
            params![id, when],
        )
        .map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "INSERT INTO diary(version,kind,topic,prev,new,text,created) VALUES((SELECT COALESCE(MAX(version),0)+1 FROM diary),'experiment','','','kept','Experiment kept: it won on frozen days and recent signals',?1)",
            params![when],
        );
        Ok(format!(
            "experiment {id} kept: won on frozen days and recent signals"
        ))
    } else {
        undo_experiment(conn, id, when)?;
        Ok(format!(
            "experiment {id} undone: no clear win; policy unchanged"
        ))
    }
}

/// Rollback: restores the baseline for live *and* kept experiments,
/// so an owner can always take a variation back down.
fn undo_experiment(conn: &Connection, id: i64, when: i64) -> Result<String, String> {
    let changed = conn
        .execute(
            "UPDATE experiments SET state='undone', evaluated=?2 WHERE id=?1 AND state IN ('live','kept')",
            params![id, when],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err(format!("experiment {id} is not live or kept"));
    }
    let _ = conn.execute(
        "INSERT INTO diary(version,kind,topic,prev,new,text,created) VALUES((SELECT COALESCE(MAX(version),0)+1 FROM diary),'experiment','','','undone','Experiment undone: the variation did not clearly win; learned policy is unchanged',?1)",
        params![when],
    );
    Ok(format!("experiment {id} undone"))
}

fn cmd_experiment(args: &[String]) {
    let conn = open_db();
    match args.first().map(String::as_str) {
        Some("start") => {
            let (Some(topic), Some(delta_s)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: rainbow experiment start <topic> <delta -2..2>");
                std::process::exit(2);
            };
            let Ok(delta) = delta_s.parse::<i64>() else {
                eprintln!("delta must be an integer");
                std::process::exit(2);
            };
            match start_experiment(&conn, topic, delta, now()) {
                Ok(id) => println!(
                    "experiment {id} live: boost {topic} by {delta} (two weeks; kept only on a clear win)"
                ),
                Err(e) => err_exit(&e),
            }
        }
        Some("status") => {
            if let Ok(mut st) =
                conn.prepare("SELECT id,topic,delta,state,started FROM experiments ORDER BY id")
                && let Ok(rows) = st.query_map([], |r| {
                    Ok(format!(
                        "#{} {} delta={} state={} started={}",
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?
                    ))
                })
            {
                for row in rows.flatten() {
                    println!("{row}");
                }
            }
        }
        Some("evaluate" | "finalize" | "undo") => {
            let Some(id_s) = args.get(1) else {
                eprintln!("usage: rainbow experiment evaluate|finalize|undo <id>");
                std::process::exit(2);
            };
            let Ok(id) = id_s.parse::<i64>() else {
                eprintln!("id must be an integer");
                std::process::exit(2);
            };
            let result = match args[0].as_str() {
                "evaluate" => {
                    evaluate_experiment(&conn, id, now()).map(|v| format!("experiment {id}: {v:?}"))
                }
                "finalize" => finalize_experiment(&conn, id, now()),
                _ => undo_experiment(&conn, id, now()),
            };
            match result {
                Ok(msg) => println!("{msg}"),
                Err(e) => err_exit(&e),
            }
        }
        _ => {
            eprintln!("usage: rainbow experiment start|status|evaluate|finalize|undo [args]");
            std::process::exit(2);
        }
    }
}

/// Distinct topics with live story counts, busiest first.
/// Topic tiles for /topics: each topic with its live story count and the
/// newest headline (id + title), so the page shows what is inside a topic at
/// a glance instead of a bare list. Ordered by count, then name.
fn topic_tiles(conn: &Connection) -> Vec<(String, i64, i64, String)> {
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

/// Minimal percent-encoder for href values built from user data.
fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Topic browse view: one topic's stories in the same learned order as
/// the feed, paginated by offset. A browse list like search, not a
/// sealed feed: the pinning invariant belongs to the main feed only.
fn topic_feed_html(conn: &Connection, topic: &str, pg: usize, now_ts: i64) -> String {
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
        .skip((pg - 1) * PAGE_SIZE)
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
    format!("{head}{cards}{}", pager_html(pg, total > pg * PAGE_SIZE))
}

fn feed_order_with<F: Fn(&str) -> i64>(mut stories: Vec<Story>, delta: F) -> Vec<Story> {
    stories.sort_by(|a, b| {
        // Bounded delta: at most 5, so a major event (high
        // significance) can never be pushed below lesser news.
        (b.significance + delta(&b.topic))
            .cmp(&(a.significance + delta(&a.topic)))
            .then(b.published.cmp(&a.published))
            .then(b.id.cmp(&a.id))
    });
    let substantive = stories.iter().filter(|s| s.significance > 0).count();
    if substantive >= 5 {
        stories.retain(|s| s.significance > 0);
    }
    let head = stories.len().min(10);
    let topics: Vec<&str> = stories[..head].iter().map(|s| s.topic.as_str()).collect();
    if topics
        .iter()
        .collect::<std::collections::HashSet<_>>()
        .len()
        < 3
        && stories.len() > head
    {
        for (i, s) in stories.iter().enumerate().skip(head) {
            if !topics.contains(&s.topic.as_str())
                && topics
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    < 3
            {
                stories.swap(i, head - 1);
                break;
            }
        }
    }
    stories
}

fn feed_order(stories: Vec<Story>) -> Vec<Story> {
    feed_order_with(stories, |_| 0)
}

fn load_stories(conn: &Connection) -> Vec<Story> {
    feed_order(load_stories_sorted(conn))
}

fn load_stories_sorted(conn: &Connection) -> Vec<Story> {
    let Ok(mut stmt) = conn.prepare("SELECT id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected FROM stories ORDER BY significance DESC, published DESC, id DESC") else { return vec![] };
    let rows = stmt
        .query_map([], |r| {
            Ok(Story {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                summary: r.get(3)?,
                body: r.get(4)?,
                source: r.get(5)?,
                topic: r.get(6)?,
                lang: r.get(7)?,
                published: r.get(8)?,
                significance: r.get(9)?,
                independent: r.get(10)?,
                revision: r.get(11)?,
                corrected: r.get::<usize, i64>(12).unwrap_or(0) != 0,
            })
        })
        .ok();
    rows.map_or_default(|it| it.filter_map(Result::ok).collect())
}
fn load_stories_learned(conn: &Connection) -> Vec<Story> {
    let deltas = topic_deltas(conn);
    feed_order_with(load_stories_sorted(conn), |t| *deltas.get(t).unwrap_or(&0))
}
/// T20: feed composition and anchor lookup never need full bodies.
fn load_stories_lite(conn: &Connection) -> Vec<Story> {
    let Ok(mut stmt) = conn.prepare("SELECT id,url,title,summary,source,topic,lang,published,significance,independent,revision,corrected FROM stories ORDER BY significance DESC, published DESC, id DESC") else { return vec![] };
    let rows = stmt
        .query_map([], |r| {
            Ok(Story {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                summary: r.get(3)?,
                body: String::new(),
                source: r.get(4)?,
                topic: r.get(5)?,
                lang: r.get(6)?,
                published: r.get(7)?,
                significance: r.get(8)?,
                independent: r.get(9)?,
                revision: r.get(10)?,
                corrected: r.get::<usize, i64>(11).unwrap_or(0) != 0,
            })
        })
        .ok();
    rows.map_or_default(|it| it.filter_map(Result::ok).collect())
}
fn load_stories_learned_lite(conn: &Connection) -> Vec<Story> {
    let deltas = topic_deltas(conn);
    feed_order_with(load_stories_lite(conn), |t| *deltas.get(t).unwrap_or(&0))
}

/// I06: load stories by sealed ids, preserving sealed order,
/// without any ranking pass.
fn load_stories_by_ids(conn: &Connection, ids: &[i64]) -> Vec<Story> {
    ids.iter().filter_map(|id| get_story(conn, *id)).collect()
}

/// I06: distinct exhaustion states: `empty` (no stories at all),
/// `past-end` (stories exist but this page is beyond them),
/// `none` otherwise.
fn exhaustion_state(story_count: usize, ids_len: usize) -> &'static str {
    if story_count == 0 {
        "empty"
    } else if ids_len == 0 {
        "past-end"
    } else {
        "none"
    }
}

/// Control ranking: significance only, no learned or explicit
/// deltas. `rainbow ranking compare` diffs this against the
/// learned ranking so preference effects stay inspectable.
fn load_stories_control(conn: &Connection) -> Vec<Story> {
    feed_order(load_stories_sorted(conn))
}

fn cmd_ranking(args: &[String]) {
    if args.first().is_none_or(|a| a != "compare") {
        err_exit("usage: rainbow ranking compare");
    }
    let conn = open_db();
    let control: Vec<i64> = load_stories_control(&conn)
        .iter()
        .take(10)
        .map(|s| s.id)
        .collect();
    let learned: Vec<i64> = load_stories_learned(&conn)
        .iter()
        .take(10)
        .map(|s| s.id)
        .collect();
    println!("control (top 10): {control:?}");
    println!("learned (top 10): {learned:?}");
    println!(
        "same top 10: {}",
        control.iter().zip(&learned).all(|(a, b)| a == b)
    );
}

// ---- seed fictional corpus (clearly labelled fixtures, no real articles) ----
#[allow(clippy::too_many_lines)]
fn seed(conn: &Connection) {
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| {
            r.get::<usize, i64>(0)
        })
        .unwrap_or(0);
    if n > 0 {
        return;
    }
    // (title, body, topic, significance, source, lang)
    let fixtures: Vec<(&str, &str, &str, i64, &str, &str)> = vec![
        (
            "Moon landing anniversary prompts new look at lunar samples",
            "A fictional fixture story. Researchers describe a fresh analysis of archived lunar material, and what it could still teach about the early solar system.",
            "science",
            4,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "Moon landing anniversary prompts new look at lunar samples",
            "A fictional fixture story. Researchers describe a fresh analysis of archived lunar material, and what it could still teach about the early solar system.",
            "science",
            4,
            "Fixture Copy (synthetic)",
            "en",
        ),
        (
            "City unveils quieter bus fleet after neighbourhood trial",
            "A fictional fixture story. A city says overnight noise complaints fell during a six-week trial of electric buses on two residential routes.",
            "world",
            3,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "River festival draws record crowds",
            "A fictional fixture story. Organisers say the weekend festival along the river drew record crowds and no major incidents.",
            "world",
            1,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "Mathematicians close in on a stubborn prime conjecture",
            "A fictional fixture story. A new proof sketch has been posted for review; specialists caution that checking it will take months.",
            "math",
            3,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "Astronomers spot a fast-moving object near the Sun",
            "A fictional fixture story. Observers report a bright object whose orbit does not match the usual asteroid pattern. More tracking is under way.",
            "astronomy",
            3,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "Schools trial longer reading periods instead of extra homework",
            "A fictional fixture story. Teachers in three districts report calmer afternoons and similar test results after shifting time from homework to guided reading.",
            "education",
            2,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "Correction: earlier bus story overstated savings",
            "Correction to the bus fixture: the initial savings figure included depot upgrades and is revised down. The noise result is unchanged.",
            "world",
            2,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "Local orchestra opens free community rehearsals",
            "Brief fixture.",
            "culture",
            1,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "New telescope image shows a spiral galaxy in unusual detail",
            "A fictional fixture story. The released image resolves dust lanes that earlier surveys blurred together.",
            "astronomy",
            2,
            "Fixture Wire (synthetic)",
            "en",
        ),
        (
            "Le marche du matin attire des habitants",
            "Histoire fictive. Le marche du matin attire de nombreux habitants et les vendeurs signalent des ventes solides.",
            "world",
            1,
            "Fixture Wire (synthetic)",
            "fr",
        ),
        (
            "Harvest report: grain yields above forecast",
            "A fictional fixture story. Farmers report grain yields above the seasonal forecast after steady rain.",
            "world",
            1,
            "Fixture Wire (synthetic)",
            "en",
        ),
    ];
    for (i, (t, b, topic, sig, src, lang)) in fixtures.into_iter().enumerate() {
        insert_story(
            conn,
            &Story {
                id: 0,
                url: format!("https://fixture.rainbow.local/story-{}", i + 1),
                title: t.to_string(),
                summary: String::new(),
                body: b.to_string(),
                source: src.to_string(),
                topic: topic.to_string(),
                lang: lang.to_string(),
                published: 1_760_000_000 - i64::try_from(i).unwrap_or(0) * 3600, // stable fixture clock
                significance: sig,
                independent: i64::from(i != 1),
                revision: 1,
                corrected: t.starts_with("Correction"),
            },
        )
        .ok();
    }
    conn.execute("INSERT OR IGNORE INTO sources(name,url,topic) VALUES('Fixture Wire (synthetic)','https://fixture.rainbow.local/feed.xml','world')", []).ok();
}

// ---- X02 media: local re-encoded assets only; never hotlink or autoplay ----
fn media_kind_for(url: &str) -> Option<&'static str> {
    let u = url.to_lowercase();
    let ext = u.split(['?', '#']).next()?.rsplit('.').next()?;
    match ext {
        "jpg" | "jpeg" | "png" | "webp" | "avif" => Some("still"),
        "mp4" | "webm" | "mov" => Some("video"),
        _ => None,
    }
}
fn valid_dimensions(w: i64, h: i64) -> bool {
    (16..=4096).contains(&w) && (16..=4096).contains(&h)
}
/// ffmpeg argv to re-encode an authorized local copy. Stills are capped at
/// 800px wide; video at 960px wide, H.264/AAC, faststart. Returns None for
/// unknown kinds, which callers must not serve.
fn encode_args(kind: &str, input: &str, output: &str) -> Option<Vec<String>> {
    match kind {
        "still" => Some(vec![
            "ffmpeg".into(),
            "-y".into(),
            "-i".into(),
            input.into(),
            "-vf".into(),
            "scale=800:-1".into(),
            "-q:v".into(),
            "4".into(),
            output.into(),
        ]),
        "video" => Some(vec![
            "ffmpeg".into(),
            "-y".into(),
            "-i".into(),
            input.into(),
            "-vf".into(),
            "scale=960:-2".into(),
            "-c:v".into(),
            "libx264".into(),
            "-c:a".into(),
            "aac".into(),
            "-movflags".into(),
            "+faststart".into(),
            output.into(),
        ]),
        _ => None,
    }
}
fn media_content_type(kind: &str) -> &'static str {
    match kind {
        "still" => "image/jpeg",
        "video" => "video/mp4",
        _ => "application/octet-stream",
    }
}
/// Record an asset only after re-encoding succeeded and dimensions probed
/// within bounds. Unlicensed or unencoded remote media is never recorded.
#[allow(clippy::too_many_arguments)]
fn register_local_asset(
    conn: &Connection,
    story_id: i64,
    kind: &str,
    path: &str,
    w: i64,
    h: i64,
    credit: &str,
    alt: &str,
    origin: &str,
) -> Result<i64, String> {
    if !valid_dimensions(w, h) {
        return Err(format!("asset dimensions {w}x{h} out of bounds"));
    }
    if encode_args(kind, "in", "out").is_none() {
        return Err(format!("unknown asset kind {kind}"));
    }
    conn.execute(
        "INSERT INTO assets(story_id,kind,path,width,height,credit,alt,origin_url,licensed,created) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,1,?9)",
        params![story_id, kind, path, w, h, credit, alt, origin, now()],
    ).map_err(|e| format!("store asset: {e}"))?;
    Ok(conn.last_insert_rowid())
}
fn probe_dimensions(path: &str) -> Option<(i64, i64)> {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0",
            path,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.trim().split(',');
    let w: i64 = parts.next()?.trim().parse().ok()?;
    let h: i64 = parts.next()?.trim().parse().ok()?;
    if valid_dimensions(w, h) {
        Some((w, h))
    } else {
        None
    }
}
/// Asset rows are local files with generated flat names. Reject any
/// stored path that could escape the assets directory.
fn safe_asset_rel(rel: &str) -> bool {
    !rel.is_empty() && !rel.contains("..") && !rel.contains('/') && !rel.contains('\\')
}

fn assets_html(conn: &Connection, story_id: i64) -> String {
    let rows: Vec<(i64, String, i64, i64, String, String)> = match conn.prepare(
        "SELECT id,kind,width,height,credit,alt FROM assets WHERE story_id=?1 AND licensed=1 ORDER BY id",
    ) {
        Ok(mut st) => st.query_map([story_id], |r| {
            Ok((r.get::<usize, i64>(0)?, r.get::<usize, String>(1)?, r.get::<usize, i64>(2)?, r.get::<usize, i64>(3)?, r.get::<usize, String>(4)?, r.get::<usize, String>(5)?))
        }).map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    rows.iter().map(|(id, kind, w, h, credit, alt)| {
        let credit_html = if credit.is_empty() { String::new() } else { format!("<p class=\"credit\">{}</p>", esc(credit)) };
        match kind.as_str() {
            "video" => {
                let label = if alt.is_empty() { String::new() } else { format!(" aria-label=\"{}\"", esc(alt)) };
                format!("<figure><video controls preload=\"metadata\" width=\"{w}\" height=\"{h}\"{label}><source src=\"/media/{id}\" type=\"video/mp4\"></video>{credit_html}</figure>")
            }
            _ => format!("<figure><img src=\"/media/{id}\" width=\"{w}\" height=\"{h}\" alt=\"{}\" loading=\"lazy\">{credit_html}</figure>", esc(alt)),
        }
    }).collect()
}
#[allow(clippy::too_many_lines)]
fn cmd_media(args: &[String]) {
    // Low-disk order (architecture §9): media stops first, then
    // fetching; reads never stop. Refuse before any download.
    if !disk_writes_ok(&data_dir()) {
        eprintln!("low disk: refusing media writes; feed reads unaffected");
        return;
    }
    if args.first().is_none_or(|a| a != "import") || args.len() < 4 {
        err_exit(
            "usage: rainbow media import <story_id> <url> [credit] [alt]  (authorized media only; re-encoded locally; omit alt for decorative media)",
        );
    }
    let story_id: i64 = args[1]
        .parse()
        .unwrap_or_else(|_| err_exit("story_id must be an integer"));
    let url = &args[2];
    // A local file path is the owner's own authorized file (fixtures,
    // scans): no network involved, so the SSRF guards do not apply.
    // Anything that is not a local file still goes through check_url and
    // the pinned, redirect-rechecking fetch.
    let local_input = std::path::Path::new(url).is_file();
    if !local_input {
        check_url(url).unwrap_or_else(|e| err_exit(&format!("media URL refused: {e}")));
    }
    let Some(kind) = media_kind_for(url) else {
        err_exit("media URL extension is not a known still or video type");
    };
    let conn = open_db();
    let dir = data_dir().join("assets");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| err_exit(&format!("asset dir: {e}")));
    let out_name = format!(
        "{story_id}-{kind}.{}",
        if kind == "still" { "jpg" } else { "mp4" }
    );
    let out_path = dir.join(&out_name);
    let encoded = if local_input {
        // The owner's own file: re-encode straight from the path.
        match encode_args(kind, url, out_path.to_str().unwrap_or_default()) {
            Some(parts) => std::process::Command::new(&parts[0])
                .args(&parts[1..])
                .status()
                .is_ok_and(|st| st.success()),
            None => false,
        }
    } else {
        let tmp_in = dir.join(format!("tmp-{story_id}-{kind}"));
        // Same policy interface as fetch_hop_by_hop: no -L; each Location is
        // re-checked with check_url before the next request.
        let mut current_url = url.clone();
        let mut dl = Err(std::io::Error::other("no attempt"));
        for hop in 0..=MAX_REDIRECTS {
            let Ok((host, port, ip)) = resolve_public_target(&current_url) else {
                break;
            };
            let header_path = unique_temp_header("media-headers", hop);
            let addr = if ip.is_ipv6() {
                format!("[{ip}]")
            } else {
                ip.to_string()
            };
            let pin_arg = format!("{host}:{port}:{addr}");
            let status = std::process::Command::new("curl")
                .args([
                    "--max-time",
                    "30",
                    "--max-filesize",
                    "20971520",
                    "-sS",
                    "--proto",
                    "=http,https",
                    "--resolve",
                    &pin_arg,
                    "-D",
                ])
                .arg(&header_path)
                .args(["-o"])
                .arg(&tmp_in)
                .arg(&current_url)
                .status();
            let headers = std::fs::read_to_string(&header_path).unwrap_or_default();
            let _ = std::fs::remove_file(&header_path);
            let code: i32 = headers
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|c| c.parse().ok())
                .unwrap_or(0);
            if (300..400).contains(&code)
                && let Some(loc) = header_value(&headers, "location")
            {
                if hop == MAX_REDIRECTS {
                    dl = Err(std::io::Error::other("too many redirects"));
                    break;
                }
                current_url = resolve_location(&current_url, loc);
                continue;
            }
            dl = status;
            break;
        }
        let encoded = match (
            dl,
            encode_args(
                kind,
                tmp_in.to_str().unwrap_or_default(),
                out_path.to_str().unwrap_or_default(),
            ),
        ) {
            (Ok(downloaded), Some(parts)) if downloaded.success() => {
                std::process::Command::new(&parts[0])
                    .args(&parts[1..])
                    .status()
                    .is_ok_and(|st| st.success())
            }
            _ => false,
        };
        let _ = std::fs::remove_file(&tmp_in);
        encoded
    };
    if !encoded {
        println!("Could not re-encode {url}; link to publisher instead: {url}");
        err_exit("media re-encode failed; nothing stored");
    }
    let Some((w, h)) = probe_dimensions(out_path.to_str().unwrap_or_default()) else {
        let _ = std::fs::remove_file(&out_path);
        err_exit("re-encoded media failed dimension probe; nothing stored");
    };
    let credit = args.get(3).map_or("", String::as_str);
    let alt: String = args
        .get(4)
        .map_or("", String::as_str)
        .trim()
        .chars()
        .take(300)
        .collect();
    match register_local_asset(&conn, story_id, kind, &out_name, w, h, credit, &alt, url) {
        Ok(id) => println!("Asset {id}: local {kind} {w}x{h} for story {story_id}"),
        Err(e) => err_exit(&e),
    }
}

// ---- X03 embeddings: optional local provider, lexical fallback ----
const EMBEDDING_MODEL: &str = "rainbow-hash-v1";
const EMBEDDING_DIM: usize = 64;
// Safety valve for the semantic-fallback scan, not a working bound:
// retention keeps the partition to visible stories (hundreds to a few
// thousand), and scoring all of it is sub-millisecond. Only reachable
// with retention disabled over a long period; if it ever trips, the
// newest story_ids win (a sensible bias for a news feed).
const EMBEDDING_SCAN_CAP: i64 = 20_000;
// G14: /search ranks the whole match set (capped for safety) and serves
// it 20 ids per page.
const SEARCH_RANK_CAP: usize = 200;
const SEARCH_PAGE_SIZE: usize = 20;
/// Deterministic in-process CPU embedding: hashed keyword buckets.
/// No network, no model files; replaced by a real provider behind the
/// same partition/reindex contract when one is configured.
fn embed_text(text: &str) -> Vec<f64> {
    let mut v = vec![0.0f64; EMBEDDING_DIM];
    for kw in keywords(text) {
        let h = fnv(&kw);
        let idx = usize::try_from(h % EMBEDDING_DIM as u64).unwrap_or(0);
        v[idx] += if h & 1 == 0 { 1.0 } else { -1.0 };
    }
    let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if norm > 0.0 {
        for x in &mut v {
            *x /= norm;
        }
    }
    v
}
fn cosine(a: &[f64], b: &[f64]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn vector_to_json(v: &[f64]) -> String {
    format!(
        "[{}]",
        v.iter()
            .map(|x| format!("{x:.4}"))
            .collect::<Vec<_>>()
            .join(",")
    )
}
fn json_to_vector(s: &str) -> Vec<f64> {
    s.trim_matches(|c| c == '[' || c == ']')
        .split(',')
        .filter_map(|x| x.trim().parse::<f64>().ok())
        .collect()
}
/// Ranked story ids from one model's partition only, bounded candidate
/// scan, best matches first. Empty when the partition has no vectors, so
/// callers fall back to lexical search.
/// U02: FTS over current revisions (external-content index kept
/// current by `insert_story`). Terms are quoted so punctuation and
/// injection attempts cannot alter the query. Matches are bm25-ranked
/// (`docs/eval-search-2026-12-30.md`): without the ordering, LIMIT keeps
/// the first twenty index hits in scan order, not the best twenty, and
/// multi-word queries never surface the true answer.
#[allow(clippy::cast_possible_wrap)]
fn search_fts(conn: &Connection, query: &str, limit: usize) -> Vec<i64> {
    let terms = keywords(query);
    if terms.is_empty() {
        return Vec::new();
    }
    let match_expr = terms
        .iter()
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" OR ");
    let Ok(mut st) = conn.prepare(
        "SELECT rowid FROM stories_fts WHERE stories_fts MATCH ?1 ORDER BY bm25(stories_fts) LIMIT ?2",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = st.query_map(params![match_expr, limit as i64], |r| {
        r.get::<usize, i64>(0)
    }) else {
        return Vec::new();
    };
    rows.filter_map(Result::ok).collect()
}

/// /search maps ranked ids to stories through the FULL store
/// (`load_stories_sorted`): ranked hits must never be dropped for being
/// feed-display filler (significance 0), or the truth the ranking just
/// found disappears (`docs/eval-search-2026-12-30.md` addendum). Order
/// stays the ranking's order.
fn stories_for_ranked_ids(conn: &Connection, ranked: &[i64]) -> Vec<Story> {
    if ranked.is_empty() {
        return Vec::new();
    }
    // G7: select only the ranked rows by primary key instead of mapping the
    // whole store (every body) into a HashMap. Rank order is restored below
    // by walking the ranked id list, so significance-0 hits survive exactly
    // as before while the scan is bounded by the result size.
    let placeholders: Vec<String> = (0..ranked.len()).map(|i| format!("?{}", i + 1)).collect();
    let mut sql = String::from(
        "SELECT id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected FROM stories WHERE id IN (",
    );
    sql.push_str(&placeholders.join(","));
    sql.push(')');
    let mut by_id: HashMap<i64, Story> = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(&sql) {
        let params: Vec<&dyn rusqlite::ToSql> =
            ranked.iter().map(|id| id as &dyn rusqlite::ToSql).collect();
        if let Ok(rows) = stmt.query_map(params.as_slice(), |r| {
            Ok(Story {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                summary: r.get(3)?,
                body: r.get(4)?,
                source: r.get(5)?,
                topic: r.get(6)?,
                lang: r.get(7)?,
                published: r.get(8)?,
                significance: r.get(9)?,
                independent: r.get(10)?,
                revision: r.get(11)?,
                corrected: r.get::<_, i64>(12).unwrap_or(0) != 0,
            })
        }) {
            for story in rows.flatten() {
                by_id.insert(story.id, story);
            }
        }
    }
    ranked.iter().filter_map(|id| by_id.remove(id)).collect()
}

/// U02: escaped snippet around the first term match. Markup is
/// added only around already-escaped text, so story content can
/// never inject HTML.
fn safe_snippet(text: &str, terms: &[String], radius: usize) -> String {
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
    let Some(mp) = window.to_lowercase().find(term.as_str()) else {
        return esc(window);
    };
    let (pre, mid_rest) = window.split_at(mp);
    let (mid, post) = mid_rest.split_at(term.len());
    format!("{}<mark>{}</mark>{}", esc(pre), esc(mid), esc(post))
}

fn search_ranked(conn: &Connection, query: &str, model: &str, limit: usize) -> Vec<i64> {
    // Score the whole partition. Retention bounds it to visible
    // stories; the LIMIT is only a pathological safety valve (see
    // EMBEDDING_SCAN_CAP). An earlier cap*4 slice scored just the
    // first 200 index rows, silently dropping most of a grown
    // partition.
    let rows: Vec<(i64, String)> = match conn.prepare(
        "SELECT story_id, vector FROM embeddings WHERE model=?1 ORDER BY story_id DESC LIMIT ?2",
    ) {
        Ok(mut st) => st
            .query_map(rusqlite::params![model, EMBEDDING_SCAN_CAP], |r| {
                Ok((r.get::<usize, i64>(0)?, r.get::<usize, String>(1)?))
            })
            .map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    if rows.is_empty() {
        return Vec::new();
    }
    let qv = embed_text(query);
    let mut scored: Vec<(f64, i64)> = rows
        .iter()
        .map(|(id, vec)| (cosine(&qv, &json_to_vector(vec)), *id))
        .filter(|(score, _)| *score > 0.0)
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|(_, id)| id).collect()
}
/// Complete reindex before swap: every vector is computed first, then a
/// single transaction replaces the model's partition. A failure mid-way
/// leaves the previous partition untouched.
fn reindex(conn: &Connection, model: &str) -> Result<usize, String> {
    let stories = load_stories(conn);
    let computed: Vec<(i64, i64, String)> = stories
        .iter()
        .map(|s| {
            (
                s.id,
                s.revision,
                vector_to_json(&embed_text(&format!(
                    "{} {} {}",
                    s.title, s.summary, s.body
                ))),
            )
        })
        .collect();
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM embeddings WHERE model=?1", [model])
        .map_err(|e| e.to_string())?;
    for (id, rev, vec) in &computed {
        tx.execute(
            "INSERT INTO embeddings(model,story_id,revision,vector,dim,created) VALUES(?1,?2,?3,?4,?5,?6)",
            params![model, id, rev, vec, i64::try_from(EMBEDDING_DIM).unwrap_or(64), now()],
        ).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(computed.len())
}
fn cmd_reindex(args: &[String]) {
    let model = args.first().map_or(EMBEDDING_MODEL, String::as_str);
    let conn = open_db();
    match reindex(&conn, model) {
        Ok(n) => println!("Reindexed {n} stories with {model}"),
        Err(e) => err_exit(&format!("reindex failed: {e}")),
    }
}

/// E05: typed timeline entries from dated sentences in stored text.
/// The full sentence is kept as the text equivalent / source.
fn extract_timeline(text: &str) -> Vec<String> {
    const MONTHS: [&str; 23] = [
        "Jan",
        "January",
        "Feb",
        "February",
        "Mar",
        "March",
        "Apr",
        "April",
        "May",
        "Jun",
        "June",
        "Jul",
        "July",
        "Aug",
        "August",
        "Sep",
        "September",
        "Oct",
        "October",
        "Nov",
        "November",
        "Dec",
        "December",
    ];
    let mut out: Vec<String> = Vec::new();
    for sentence in text.split(". ") {
        let s = sentence.trim().trim_end_matches('.').to_string();
        if s.is_empty() || out.contains(&s) {
            continue;
        }
        let has_month = s.split_whitespace().any(|w| {
            let bare: String = w.chars().filter(char::is_ascii_alphabetic).collect();
            MONTHS.iter().any(|m| {
                bare == *m
                    || bare.starts_with(&format!("{m} "))
                    || bare.starts_with(m)
                        && bare[m.len()..]
                            .chars()
                            .next()
                            .is_some_and(|c| !c.is_ascii_alphabetic())
            })
        });
        let has_year = s.split_whitespace().any(|w| {
            let digits: String = w.chars().filter(char::is_ascii_digit).collect();
            digits.len() == 4 && digits.starts_with("19")
                || digits.len() == 4 && digits.starts_with("20")
        });
        if has_month || has_year {
            out.push(s);
            if out.len() >= 5 {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
fn timeline_html(text: &str) -> String {
    // Clean HTML attribute residue first so a dated sentence carrying junk
    // (data-...="...") does not render the raw attributes, then drop
    // trailing feed boilerplate so a credit sentence's year ("...Watch in
    // 2027 appeared first on ...") is not mined as a timeline entry.
    let cleaned =
        strip_trailing_publisher_credit(&strip_trailing_read_more_at(&strip_attr_residue(text)));
    timeline_list_html(&extract_timeline(&cleaned))
}

fn timeline_list_html(entries: &[String]) -> String {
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

fn story_timeline_entries(s: &Story) -> Vec<String> {
    if readable_body(&s.body, &s.title).trim().is_empty() {
        return Vec::new();
    }
    let cleaned =
        strip_trailing_publisher_credit(&strip_trailing_read_more_at(&strip_attr_residue(&s.body)));
    extract_timeline(&cleaned)
}

/// Which source produced the figures shown. Model enrichment is
/// only claimed when a local provider is configured and the daily
/// budget allows; otherwise the honest answer is the extractive
/// fallback (the same figures enrichment produces today).
fn figures_source(entries: &[(String, String)], conn: &Connection, now: i64) -> &'static str {
    if effective_strategy(entries, "figures") != "model" || !provider_available(entries, "figures")
    {
        return "extractive";
    }
    let limit = entries
        .iter()
        .find(|(k, _)| k == "model.figures.daily_limit")
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(10);
    if claim_budget(conn, "figures", limit, now).is_some() {
        "model"
    } else {
        "extractive (budget exhausted)"
    }
}

/// E05 live enrichment: extractive figures first, then, only when a
/// local model provider is configured for `figures` and budget is
/// claimed, model-proposed sentences. A proposed sentence is kept
/// only if it appears verbatim in the stored body or summary, so
/// enrichment can never invent a number.
fn figures_for_story(conn: &Connection, s: &Story) -> Vec<Figure> {
    // A placeholder-only story has no article text to ground a figure on.
    if placeholder_only(s) {
        return Vec::new();
    }
    // Strip HTML attribute residue some feeds leak into the body, so figures
    // are extracted from clean text; otherwise a junk run like
    // data-chronoton-post-id="1153980" gets picked up as a "figure".
    // Trailing feed boilerplate drops too: its caption sentence ("The post
    // <title> appeared first on <site>.") once became a figure's source.
    let body =
        strip_trailing_publisher_credit(&strip_trailing_read_more_at(&strip_attr_residue(&s.body)));
    let summary = strip_trailing_publisher_credit(&strip_trailing_read_more_at(
        &strip_attr_residue(&s.summary),
    ));
    let mut out = enrich_figures(&body, &summary);
    let entries = config_entries();
    if figures_source(&entries, conn, now()) != "model" {
        return out;
    }
    let Some(pr) = provider_for(&entries, "figures") else {
        return out;
    };
    let Some((_, sys)) = prompt_for("figures") else {
        return out;
    };
    let Some(reply) = chat_completion(
        &pr.endpoint,
        &pr.model,
        sys,
        &format!(
            "Story {} (revision {}): {}\n\nText:\n{}",
            s.id, s.revision, s.title, body
        ),
    ) else {
        return out;
    };
    let mut accepted = String::new();
    for line in reply.lines() {
        let line = line.trim().trim_start_matches("- ").trim();
        if line.chars().any(|c| c.is_ascii_digit())
            && (body.contains(line) || summary.contains(line))
        {
            accepted.push_str(line);
            accepted.push_str(". ");
        }
    }
    for f in extract_figures(&accepted) {
        if !out.iter().any(|g| g.sentence == f.sentence) {
            out.push(f);
        }
    }
    out
}

/// Figures shown on the page/sheet: extraction stays pure, while any figure
/// whose sentence is already visible in the story timeline is dropped there
/// so the reader never sees the same sentence twice.
fn figures_html_for_story(conn: &Connection, s: &Story) -> String {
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

// ---- S02: story gists (grounded or absent) ----

/// Keep only model-summary sentences whose numbers and quoted spans appear
/// verbatim in the source text. Sentences failing the guard are dropped:
/// grounded or silent. A number written in words is not checkable, so the
/// guard covers digit tokens; the citations still let the reader verify.
fn sentence_grounded(sentence: &str, source: &str) -> bool {
    let lo = source.to_lowercase();
    for word in sentence.split_whitespace() {
        let w: String = word
            .chars()
            .filter(|c| c.is_ascii_digit() || matches!(c, '.' | '%' | '$' | ','))
            .collect();
        let w = w.trim_matches(|c| c == '.' || c == ',');
        if !w.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        if !lo.contains(&w.to_lowercase()) {
            return false;
        }
    }
    let mut in_quote = false;
    let mut span = String::new();
    for c in sentence.chars() {
        if c == '"' {
            if in_quote && !lo.contains(&span.to_lowercase()) {
                return false;
            }
            span.clear();
            in_quote = !in_quote;
        } else if in_quote {
            span.push(c);
        }
    }
    // An unterminated quote must also appear in the source; everything
    // else in the sentence already passed.
    !(in_quote && !span.is_empty() && !lo.contains(&span.to_lowercase()))
}

/// Split prose into sentences on . ! ? terminators, keeping the terminator.
/// A terminator only ends a sentence when whitespace, end of input, or a
/// closing quote/bracket follows it: dots inside words (Lemmy.world), URLs,
/// and version numbers stay intact.
fn split_sentences(text: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0;
    for (idx, &(_, c)) in chars.iter().enumerate() {
        if matches!(c, '.' | '!' | '?') {
            let ends = match chars.get(idx + 1) {
                None => true,
                Some(&(_, n)) => n.is_whitespace() || matches!(n, '"' | '\'' | ')' | ']' | '*'),
            };
            if ends {
                // Closing quotes/brackets glued to the terminator belong to
                // this sentence ("...battleship.'"), not an orphan fragment.
                let mut last = idx;
                while let Some(&(_, n)) = chars.get(last + 1) {
                    if matches!(n, '"' | '\'' | ')' | ']' | '*') {
                        last += 1;
                    } else {
                        break;
                    }
                }
                let end = chars[last].0 + chars[last].1.len_utf8();
                out.push(&text[start..end]);
                start = end;
            }
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

fn guard_summary_sentences(reply: &str, source: &str) -> Vec<String> {
    let mut kept = Vec::new();
    for line in reply.lines() {
        let line = line.trim().trim_start_matches("- ").trim();
        if line.is_empty() || line == "INSUFFICIENT" {
            continue;
        }
        for part in split_sentences(line) {
            let part = part.trim();
            if part.chars().count() < 20 {
                continue;
            }
            if sentence_grounded(part, source) {
                kept.push(part.to_string());
            }
        }
    }
    kept
}

/// Extractive fallback (and citation source): the validated top sentences of
/// the stored text that match the title's keywords, each at its exact
/// offsets. Never an invention; nothing validating means no gist.
/// A segment that opens with two or more consecutive capitalised words is
/// shaped like glued feed furniture (an author surname plus a section
/// heading) rather than prose. Live story 1578's gist opened with
/// "Willis Student performance No year in education news ..." after a
/// period inside "Daniel J. Willis" split the sentence and the next
/// segment started with the surname plus a heading. A genuine opener like
/// "No year in education ..." or "There, that's better ..." has at most
/// one capitalised word before the run breaks, so it stays; acronym openers
/// ("NASA announces ...") have capitals inside the word and stay too. The
/// misfire is soft: a real two-capital opener ("United States officials
/// ...") loses to a runner-up that is also a validated sentence, and the
/// caller keeps the flagged order when nothing clean exists, so the guard
/// alone can never empty a gist.
fn opens_with_name_pile(seg: &str) -> bool {
    let mut capitals = 0;
    for w in seg.split_whitespace() {
        let mut chars = w.chars();
        let head_upper = chars.next().is_some_and(char::is_uppercase);
        let rest_lower = chars.all(|c| !c.is_uppercase());
        if head_upper && rest_lower && w.chars().count() >= 2 {
            capitals += 1;
            if capitals >= 2 {
                return true;
            }
        } else {
            break;
        }
    }
    false
}

fn extractive_gist(body: &str, terms: &[String]) -> Option<(String, Vec<EvidencePassage>)> {
    let mut scored: Vec<(usize, &str)> = Vec::new();
    for part in body.split('.') {
        let seg = part.trim();
        if seg.is_empty() || !seg.chars().next().is_some_and(char::is_alphabetic) {
            continue;
        }
        let lo = seg.to_lowercase();
        let hits = terms.iter().filter(|t| lo.contains(t.as_str())).count();
        if hits > 0 {
            scored.push((hits, seg));
        }
    }
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    // Demote furniture-shaped segments (see opens_with_name_pile); when
    // every candidate is flagged the scored order stands unchanged.
    let (mut clean, flagged): (Vec<_>, Vec<_>) = scored
        .into_iter()
        .partition(|(_, seg)| !opens_with_name_pile(seg));
    if clean.is_empty() {
        clean = flagged;
    }
    let mut gist = String::new();
    let mut cites: Vec<EvidencePassage> = Vec::new();
    for (_, seg) in clean.into_iter().take(3) {
        if cites.iter().any(|c| c.excerpt == seg) {
            continue;
        }
        let Some((start, end)) = find_evidence(body, seg) else {
            continue;
        };
        let ev = EvidencePassage {
            story_id: 0,
            revision: 0,
            start,
            end,
            excerpt: seg.to_string(),
        };
        if validate_evidence(body, &ev) {
            gist.push_str(seg);
            gist.push_str(". ");
            cites.push(ev);
        }
    }
    if cites.is_empty() {
        None
    } else {
        Some((gist.trim().to_string(), cites))
    }
}

fn citations_json(cites: &[EvidencePassage]) -> String {
    let arr: Vec<Value> = cites
        .iter()
        .map(|c| {
            json!({
                "story_id": c.story_id,
                "revision": c.revision,
                "start": c.start,
                "end": c.end,
                "excerpt": c.excerpt,
                "checked": true,
            })
        })
        .collect();
    serde_json::to_string(&arr).unwrap_or_else(|_| "[]".to_string())
}

/// S02: produce the gist for a story, pinned to its current revision. The
/// model path keeps only guard-passing sentences; any failure falls back to
/// the validated extractive passages. None means nothing grounded exists.
fn generate_summary(conn: &Connection, s: &Story) -> Option<(String, String, String)> {
    let body = display_body(conn, s);
    if body.chars().count() < 160 {
        return None; // thin sources are not summarized
    }
    let terms = keywords(&s.title);
    let (passage_gist, mut cites) = extractive_gist(&body, &terms).unwrap_or_default();
    for c in &mut cites {
        c.story_id = s.id;
        c.revision = s.revision;
    }
    let entries = config_entries();
    let (strategy, _) = resolve_strategy(&entries, conn, "summary", now());
    if strategy == "model"
        && let Some(pr) = provider_for(&entries, "summary")
        && let Some((_, sys)) = prompt_for("summary")
    {
        let user = format!(
            "Story {} (revision {}): {}\n\nText:\n{}",
            s.id, s.revision, s.title, body
        );
        if let Some(reply) = chat_completion(&pr.endpoint, &pr.model, sys, &user)
            && reply.trim() != "INSUFFICIENT"
        {
            let kept = guard_summary_sentences(&reply, &body);
            if !kept.is_empty() {
                return Some((kept.join(" "), pr.model.clone(), citations_json(&cites)));
            }
        }
    }
    if passage_gist.is_empty() {
        return None;
    }
    Some((
        passage_gist,
        "extractive".to_string(),
        citations_json(&cites),
    ))
}

fn write_summary(
    conn: &Connection,
    story_id: i64,
    revision: i64,
    body: &str,
    model: &str,
    citations: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO story_summaries(story_id,revision,body,model,citations,created) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(story_id) DO UPDATE SET revision=excluded.revision,body=excluded.body,model=excluded.model,citations=excluded.citations,created=excluded.created",
        params![story_id, revision, body, model, citations, now()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}
#[cfg(test)]
fn store_summary(
    conn: &Connection,
    story_id: i64,
    revision: i64,
    body: &str,
    model: &str,
    citations: &str,
) {
    let _ = write_summary(conn, story_id, revision, body, model, citations);
}

/// The gist for a story at its current revision, or None when stale (a
/// correction bumped the revision) or never generated.
fn summary_for(conn: &Connection, story_id: i64, revision: i64) -> Option<Value> {
    conn.query_row(
        "SELECT revision,body,model,citations FROM story_summaries WHERE story_id=?1 AND revision=?2",
        params![story_id, revision],
        |r| {
            Ok(json!({
                "revision": r.get::<_, i64>(0)?,
                "body": r.get::<_, String>(1)?,
                "model": r.get::<_, String>(2)?,
                "citations": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or_else(|_| Value::Array(Vec::new())),
            }))
        },
    )
    .ok()
}

/// A payload must not be re-enqueued when a job of the same kind is already
/// active (queued/leased) or already failed within the current budget day.
/// Re-enqueueing a payload that just failed (for example one that spent the
/// daily model budget) would only fail again until the budget refreshes at
/// the UTC day boundary, so skipping those stops the per-tick churn of failed
/// jobs. The day boundary mirrors `claim_budget` (`now / 86_400`).
fn job_active_or_failed_today(conn: &Connection, kind: &str, payload: &str, now_ts: i64) -> bool {
    let day_start = now_ts.div_euclid(86_400) * 86_400;
    conn.query_row(
        "SELECT COUNT(*) FROM jobs WHERE kind=?1 AND payload=?2 AND (status IN ('queued','leased') OR (status='failed' AND created>=?3))",
        params![kind, payload, day_start],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}

/// S02: enqueue gist jobs for page-1 stories that lack a summary for their
/// current revision. Sealed page order is already major-first; bounded per
/// run so one tick cannot flood the worker.
fn enqueue_head_summaries(conn: &Connection, cap: usize) -> i64 {
    let ids = visit_head_ids(conn);
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if summary_for(conn, id, story.revision).is_some() {
            continue;
        }
        if display_body(conn, &story).chars().count() < 160 {
            continue; // thin stories get no gist; don't cycle failed jobs
        }
        if job_active_or_failed_today(conn, "summary", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "summary", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// Broaden gists beyond the current head: every visible story can lead its
/// feed card with a grounded gist once the job worker processes it. Bounded
/// per tick; model daily budget still gates actual model calls.
fn enqueue_visible_summaries(conn: &Connection, cap: usize) -> i64 {
    let Ok(mut st) = conn.prepare(
        "SELECT id FROM stories WHERE significance > 0 AND source <> 'Fixture Wire (synthetic)' ORDER BY significance DESC, published DESC, id DESC LIMIT 1000",
    ) else {
        return 0;
    };
    let ids: Vec<i64> = match st.query_map([], |r| r.get::<_, i64>(0)) {
        Ok(rows) => rows.filter_map(Result::ok).collect(),
        Err(_) => return 0,
    };
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if summary_for(conn, id, story.revision).is_some() {
            continue;
        }
        if display_body(conn, &story).chars().count() < 160 {
            continue;
        }
        if job_active_or_failed_today(conn, "summary", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "summary", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// Saved stories are the ones the owner chose to keep, so they get a gist
/// too: newest first, bounded per run, skipping stories that already have a
/// current-revision summary or a pending job.
fn enqueue_saved_summaries(conn: &Connection, cap: usize) -> i64 {
    let Ok(mut st) = conn.prepare("SELECT story_id FROM saved ORDER BY saved_at DESC") else {
        return 0;
    };
    let ids: Vec<i64> = match st.query_map([], |r| r.get(0)) {
        Ok(rows) => rows.filter_map(Result::ok).collect(),
        Err(_) => Vec::new(),
    };
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if summary_for(conn, id, story.revision).is_some() {
            continue;
        }
        if display_body(conn, &story).chars().count() < 160 {
            continue; // thin stories get no gist; don't cycle failed jobs
        }
        if job_active_or_failed_today(conn, "summary", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "summary", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

// ---- S03: how coverage differs (grounded or absent) ----

/// The comparison cluster for a story: the story itself plus related
/// versions whose independence is recorded. Wire copies (independent=0)
/// do not count, so a story whose only related versions are wire copies
/// has no cluster: one source means one source, no manufactured balance.
fn comparison_cluster(conn: &Connection, s: &Story) -> Option<Vec<Story>> {
    let rel = related_versions(conn, s);
    let independent: Vec<Story> = rel.into_iter().filter(|o| o.independent == 1).collect();
    if independent.is_empty() {
        return None;
    }
    let mut cluster = vec![s.clone()];
    cluster.extend(independent.into_iter().take(4));
    // G6: related rows are matched body-less; the comparison grounds in
    // stored texts, so resolve each member's stored body by id (primary
    // key lookups, at most five members).
    for c in &mut cluster {
        if c.body.is_empty()
            && let Ok(body) = conn.query_row("SELECT body FROM stories WHERE id=?1", [c.id], |r| {
                r.get::<_, String>(0)
            })
        {
            c.body = body;
        }
    }
    Some(cluster)
}

/// A thin feed description would otherwise block a comparison forever.
/// When article fetch is opt-in on, fill a thin member's full text first
/// through the same guarded path ingest uses (SSRF check, size cap, no
/// sessions, no bypassing refusals). Bounded (2 per call) and tried once
/// per story: a stored failure is not retried.
fn fill_thin_members(conn: &Connection, cluster: &[Story], articles_enabled: bool) {
    if !articles_enabled {
        return;
    }
    let mut fetches_left = 2;
    for c in cluster {
        if fetches_left == 0 {
            break;
        }
        if display_body(conn, c).chars().count() >= 160 || has_full_article(conn, c.id) {
            continue;
        }
        let tried: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM article_texts WHERE story_id=?1",
                [c.id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if tried > 0 {
            continue;
        }
        fetches_left -= 1;
        let _ = maybe_fetch_article(conn, c.id, &c.url);
    }
}

/// S03: produce the comparison for a story, pinned to its current
/// revision. Grounded only in the stored texts of the cluster's sources.
/// The model path keeps only guard-passing lines; any failure falls back
/// to the validated per-source passages. None means nothing grounded
/// exists (single source, thin texts, or no validated passages).
fn generate_comparison(conn: &Connection, s: &Story) -> Option<(String, String, String)> {
    use std::fmt::Write as _;
    let cluster = comparison_cluster(conn, s)?;
    fill_thin_members(conn, &cluster, article_fetch_config(&config_entries()).0);
    let mut texts: Vec<(String, String, Story)> = Vec::new();
    for c in &cluster {
        let body = display_body(conn, c);
        if body.chars().count() < 160 {
            continue; // thin sources are not compared
        }
        texts.push((c.source.trim().to_string(), body, c.clone()));
    }
    if texts.len() < 2 {
        return None;
    }
    // Extractive passages: each source's own best sentence on the event,
    // validated at exact offsets. Never an invention.
    let mut lines = String::new();
    let mut cites: Vec<EvidencePassage> = Vec::new();
    for (source, body, story) in &texts {
        let terms = keywords(&story.title);
        let Some(sent) = best_sentence(body, &terms) else {
            continue;
        };
        let Some((start, end)) = find_evidence(body, &sent) else {
            continue;
        };
        let ev = EvidencePassage {
            story_id: story.id,
            revision: story.revision,
            start,
            end,
            excerpt: sent.clone(),
        };
        if !validate_evidence(body, &ev) {
            continue;
        }
        let _ = writeln!(lines, "{source}: {sent}");
        cites.push(ev);
    }
    if cites.len() < 2 {
        return None;
    }
    let extractive_body = lines.trim().to_string();
    let entries = config_entries();
    let (strategy, _) = resolve_strategy(&entries, conn, "comparison", now());
    if strategy == "model"
        && let Some(pr) = provider_for(&entries, "comparison")
        && let Some((_, sys)) = prompt_for("comparison")
    {
        let combined: String = texts
            .iter()
            .map(|(source, body, _)| format!("--- {source} ---\n{body}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let user = format!(
            "Story {} (revision {}): {}\n\n{}",
            s.id, s.revision, s.title, combined
        );
        if let Some(reply) = chat_completion(&pr.endpoint, &pr.model, sys, &user)
            && reply.trim() != "INSUFFICIENT"
        {
            let kept = guard_summary_sentences(&reply, &combined);
            if !kept.is_empty() {
                return Some((kept.join("\n"), pr.model.clone(), citations_json(&cites)));
            }
        }
    }
    Some((
        extractive_body,
        "extractive".to_string(),
        citations_json(&cites),
    ))
}

fn write_comparison(
    conn: &Connection,
    story_id: i64,
    revision: i64,
    body: &str,
    model: &str,
    citations: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO story_comparisons(story_id,revision,body,model,citations,created) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(story_id) DO UPDATE SET revision=excluded.revision,body=excluded.body,model=excluded.model,citations=excluded.citations,created=excluded.created",
        params![story_id, revision, body, model, citations, now()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}
#[cfg(test)]
fn store_comparison(
    conn: &Connection,
    story_id: i64,
    revision: i64,
    body: &str,
    model: &str,
    citations: &str,
) {
    let _ = write_comparison(conn, story_id, revision, body, model, citations);
}

/// The comparison for a story at its current revision, or None when a
/// correction bumped the revision or none was generated.
fn comparison_for(conn: &Connection, story_id: i64, revision: i64) -> Option<Value> {
    conn.query_row(
        "SELECT revision,body,model,citations FROM story_comparisons WHERE story_id=?1 AND revision=?2",
        params![story_id, revision],
        |r| {
            Ok(json!({
                "revision": r.get::<_, i64>(0)?,
                "body": r.get::<_, String>(1)?,
                "model": r.get::<_, String>(2)?,
                "citations": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or_else(|_| Value::Array(Vec::new())),
            }))
        },
    )
    .ok()
}

/// S03: enqueue comparison jobs for head stories that have an eligible
/// cluster (at least one independent related version) and lack a
/// comparison for their current revision. Bounded per run.
fn comparison_eligible_ids(conn: &Connection, ids: &[i64]) -> HashSet<i64> {
    let same = model_same_set(conn);
    let all = load_stories_lite(conn);
    let keys: Vec<EventKeys> = all.iter().map(keys_for).collect();
    let by_id: HashMap<i64, usize> = all.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let mut token_index: HashMap<&str, Vec<usize>> = HashMap::new();
    for (j, k) in keys.iter().enumerate() {
        if all[j].independent != 1 {
            continue;
        }
        for token in &k.tokens {
            token_index.entry(token.as_str()).or_default().push(j);
        }
    }
    let independent_urls: HashSet<&str> = all
        .iter()
        .filter(|s| s.independent == 1)
        .map(|s| s.url.as_str())
        .collect();
    let mut same_partners: HashMap<&str, Vec<&str>> = HashMap::new();
    for key in &same {
        if let Some((a, b)) = key.split_once('|') {
            same_partners.entry(a).or_default().push(b);
            same_partners.entry(b).or_default().push(a);
        }
    }
    let mut out = HashSet::new();
    for &id in ids {
        let Some(&i) = by_id.get(&id) else {
            continue;
        };
        let sk = &keys[i];
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for token in &sk.tokens {
            if let Some(list) = token_index.get(token.as_str()) {
                for &j in list {
                    *counts.entry(j).or_insert(0) += 1;
                }
            }
        }
        let token_hit = counts
            .into_iter()
            .any(|(j, n)| n >= 3 && same_event_keys(&keys[j], sk));
        let model_hit = same_partners.get(sk.url.as_str()).is_some_and(|others| {
            others
                .iter()
                .any(|u| *u != sk.url.as_str() && independent_urls.contains(u))
        });
        if token_hit || model_hit {
            out.insert(id);
        }
    }
    out
}

fn enqueue_head_comparisons(conn: &Connection, cap: usize) -> i64 {
    let ids = visit_head_ids(conn);
    let eligible = comparison_eligible_ids(conn, &ids);
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        if !eligible.contains(&id) {
            continue;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if comparison_for(conn, id, story.revision).is_some() {
            continue;
        }
        if job_active_or_failed_today(conn, "comparison", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "comparison", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// Enqueue multi-source comparisons across the active visit, not only the
/// head or first pages: a clustered event lower on the feed should also
/// get its neutral coverage note ready for the reader.
fn enqueue_visit_comparisons(conn: &Connection, cap: usize) -> i64 {
    let Some((visit_ids, _)) = active_visit(conn) else {
        return 0;
    };
    let ids = visit_ids;
    let eligible = comparison_eligible_ids(conn, &ids);
    let mut enqueued = 0;
    for id in ids {
        if enqueued >= cap {
            break;
        }
        if !eligible.contains(&id) {
            continue;
        }
        let Some(story) = get_story(conn, id) else {
            continue;
        };
        if comparison_for(conn, id, story.revision).is_some() {
            continue;
        }
        if job_active_or_failed_today(conn, "comparison", &id.to_string(), now()) {
            continue;
        }
        enqueue_job(conn, "comparison", &id.to_string());
        enqueued += 1;
    }
    i64::try_from(enqueued).unwrap_or(0)
}

/// T08: conservative event matching. Titles must share at least three
/// meaningful words and a 0.6 Jaccard overlap, from different sources.
/// Ambiguous pairs stay separate rather than merging guesses together.
fn title_tokens(title: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "a", "an", "of", "in", "on", "to", "for", "and", "with", "at", "by", "from", "is",
        "are", "was", "were", "be", "been", "after", "before", "over", "under", "says", "say",
        "new", "live", "updates", "update", "as", "its", "it", "that", "this", "will", "has",
        "have", "had", "not", "but", "or", "into", "out", "about", "more", "than", "amid", "what",
        "why", "how", "who", "when", "where", "could", "would", "should",
    ];
    let mut out: Vec<String> = Vec::new();
    for word in title.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if word.len() >= 2 && !STOP.contains(&word) && !out.iter().any(|w| w == word) {
            out.push(word.to_string());
        }
    }
    out
}

/// Precomputed per-story comparison keys: title tokens and the
/// normalized source, built once. The O(n^2) dedupe loop used to
/// re-tokenize both titles per pair (~1.6k re-tokenizations per story
/// on a 1.6k store; first-delivery pages paid ~388ms, measured
/// 2026-12-30).
struct EventKeys {
    id: i64,
    url: String,
    source: String,
    tokens: Vec<String>,
}

fn keys_for(s: &Story) -> EventKeys {
    EventKeys {
        id: s.id,
        url: s.url.clone(),
        source: s.source.trim().to_lowercase(),
        tokens: title_tokens(&s.title),
    }
}

/// The token rule on precomputed keys — identical to the rule
/// `same_event` applies; `same_event` delegates so there is one rule.
fn same_event_keys(a: &EventKeys, b: &EventKeys) -> bool {
    if a.id == b.id || a.url == b.url {
        return false;
    }
    if a.source == b.source {
        return false;
    }
    if a.tokens.len() < 3 || b.tokens.len() < 3 {
        return false;
    }
    let set_a: HashSet<&String> = a.tokens.iter().collect();
    let set_b: HashSet<&String> = b.tokens.iter().collect();
    let shared = set_a.intersection(&set_b).count();
    let union = set_a.union(&set_b).count();
    shared >= 3 && union > 0 && shared * 10 >= union * 6
}

fn same_event(a: &Story, b: &Story) -> bool {
    same_event_keys(&keys_for(a), &keys_for(b))
}

/// All other stored versions of the same event, capped for the story view.
/// Token rule first; pairs the model judged equivalent (S05, cached in
/// `cluster_judgments`) count too. The read path never calls the model.
fn related_versions(conn: &Connection, s: &Story) -> Vec<Story> {
    related_versions_same(conn, s, &model_same_set(conn))
}

/// G6: match related versions from body-less rows. The token rule only
/// needs title tokens and cached model verdicts only URLs, so loading
/// every story's full body (several times per story-page request) was
/// wasted work on the read path.
fn related_versions_same(conn: &Connection, s: &Story, same: &HashSet<String>) -> Vec<Story> {
    load_stories_lite(conn)
        .into_iter()
        .filter(|o| same_event(s, o) || same.contains(&cluster_key(&s.url, &o.url)))
        .take(10)
        .collect()
}

/// Keep the first (highest-ranked) version of each event for the feed.
/// The token rule is the fast floor; a cached model "same" (S05) also
/// merges, never the reverse, so an unjudged pair behaves as before.
fn dedupe_versions(conn: &Connection, stories: Vec<Story>) -> Vec<Story> {
    let same = model_same_set(conn);
    // Candidate index by title token: only kept stories sharing at least
    // three tokens can satisfy the token rule. This replaces the O(n^2)
    // pair scan that cost ~150 ms per fresh reload at ~1.9k stories.
    let keys: Vec<EventKeys> = stories.iter().map(keys_for).collect();
    let mut by_url: HashMap<&str, Vec<&str>> = HashMap::new();
    for key in &same {
        if let Some((a, b)) = key.split_once('|') {
            by_url.entry(a).or_default().push(b);
            by_url.entry(b).or_default().push(a);
        }
    }
    let mut token_index: HashMap<String, Vec<usize>> = HashMap::new();
    let mut kept_urls: HashSet<String> = HashSet::new();
    let mut out: Vec<Story> = Vec::new();
    let mut stories = stories.into_iter();
    for (i, k) in keys.iter().enumerate() {
        let Some(s) = stories.next() else { break };
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for token in &k.tokens {
            if let Some(list) = token_index.get(token) {
                for &j in list {
                    *counts.entry(j).or_insert(0) += 1;
                }
            }
        }
        let token_dup = counts
            .into_iter()
            .any(|(j, n)| n >= 3 && same_event_keys(&keys[j], k));
        let model_dup = by_url
            .get(k.url.as_str())
            .is_some_and(|others| others.iter().any(|u| kept_urls.contains(*u)));
        if !token_dup && !model_dup {
            out.push(s);
            kept_urls.insert(k.url.clone());
            for token in &k.tokens {
                token_index.entry(token.clone()).or_default().push(i);
            }
        }
    }
    out
}

// ---- S05: model-assisted clustering seam ----
// Evaluated in docs/eval-clustering-2026-12-30.md: the model keeps the
// token rule's merges (8/8) and recovers near-miss duplicates (26/40)
// while rejecting similar-but-different pairs. Conservative wiring per
// the eval's conclusion: the token rule stays the fast floor; the model
// only judges loose-floor pairs (shared >= 2 meaningful title tokens,
// different sources, rule did not merge); verdicts are cached in
// cluster_judgments; only a cached "same" merges, so an unreachable
// model or spent budget degrades to today's behaviour.

/// Canonical pair key: the two URLs sorted, joined with a pipe.
fn cluster_key(a: &str, b: &str) -> String {
    if a <= b {
        format!("{a}|{b}")
    } else {
        format!("{b}|{a}")
    }
}

/// Every cached "same" pair, for render-time use without per-pair queries.
/// The table is bounded by the daily cluster budget, so loading it is cheap.
fn model_same_set(conn: &Connection) -> HashSet<String> {
    let mut out = HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT key FROM cluster_judgments WHERE verdict=1")
        && let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0))
    {
        out.extend(rows.filter_map(Result::ok));
    }
    out
}

fn write_cluster_judgment(
    conn: &Connection,
    a: &str,
    b: &str,
    same: bool,
    model: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO cluster_judgments(key,verdict,model,created) VALUES(?1,?2,?3,?4) ON CONFLICT(key) DO UPDATE SET verdict=excluded.verdict,model=excluded.model,created=excluded.created",
        params![cluster_key(a, b), i64::from(same), model, now()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}
#[cfg(test)]
fn store_cluster_judgment(conn: &Connection, a: &str, b: &str, same: bool, model: &str) {
    let _ = write_cluster_judgment(conn, a, b, same, model);
}

/// Strict JSON verdict ({\"same\": true/false}); anything else is None so
/// the job retries rather than caching a guess.
fn parse_cluster_verdict(reply: &str) -> Option<bool> {
    let v: Value = serde_json::from_str(reply.trim()).ok()?;
    v.get("same")?.as_bool()
}

fn story_by_url(conn: &Connection, url: &str) -> Option<Story> {
    conn.query_row(
        "SELECT id,url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected FROM stories WHERE url=?1",
        [url],
        |r| Ok(Story { id: r.get(0)?, url: r.get(1)?, title: r.get(2)?, summary: r.get(3)?, body: r.get(4)?, source: r.get(5)?, topic: r.get(6)?, lang: r.get(7)?, published: r.get(8)?, significance: r.get(9)?, independent: r.get(10)?, revision: r.get(11)?, corrected: r.get::<usize, i64>(12).unwrap_or(0) != 0 }),
    )
    .ok()
}

/// The model call for one pair: same prompt wording and user format as the
/// evaluation (`scripts/eval_clustering.py`). Budget claimed per run; no
/// model, no verdict (the caller fails the job for a later retry).
fn generate_cluster_verdict(conn: &Connection, a: &Story, b: &Story) -> Option<(bool, String)> {
    let entries = config_entries();
    let (strategy, _) = resolve_strategy(&entries, conn, "cluster", now());
    if strategy != "model" {
        return None;
    }
    let pr = provider_for(&entries, "cluster")?;
    let (_, sys) = prompt_for("cluster")?;
    let user = format!(
        "Headline A ({}): {}\nHeadline B ({}): {}",
        a.source, a.title, b.source, b.title
    );
    let reply = chat_completion(&pr.endpoint, &pr.model, sys, &user)?;
    let same = parse_cluster_verdict(&reply)?;
    Some((same, pr.model.clone()))
}

/// Loose-floor candidate pairs for the model pass. Different sources, each
/// title >= 3 meaningful tokens (as `same_event` and the eval require),
/// shared >= 2, the rule did not merge, not already judged, and no active or
/// same-day-failed job (a just-failed pair is left alone until the daily
/// budget refreshes, so it does not churn every tick).
/// Ranked by overlap then recency; the scan is bounded to the top
/// `scan` ranked stories of the last 30 days (the feed's first page is
/// where duplicates hurt most), so one tick cannot blow up.
fn cluster_candidates(conn: &Connection, cap: usize, scan: usize, now_ts: i64) -> Vec<(i64, i64)> {
    let since = now_ts - 30 * 86_400;
    let stories: Vec<Story> = load_stories_sorted(conn)
        .into_iter()
        .filter(|s| s.published >= since)
        .take(scan)
        .collect();
    let mut judged: HashSet<String> = HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT key FROM cluster_judgments")
        && let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0))
    {
        judged.extend(rows.filter_map(Result::ok));
    }
    // Active (queued/leased) or already-failed-today payloads are skipped:
    // re-enqueuing a pair whose job just failed (say, the daily model budget
    // is spent) would only fail again until the budget refreshes at the UTC
    // day boundary, so this stops the per-tick churn of failed cluster jobs.
    let mut pending: HashSet<String> = HashSet::new();
    let day_start = now_ts.div_euclid(86_400) * 86_400;
    if let Ok(mut st) = conn
        .prepare("SELECT payload FROM jobs WHERE kind='cluster' AND (status IN ('queued','leased') OR (status='failed' AND created>=?1))")
        && let Ok(rows) = st.query_map([day_start], |r| r.get::<_, String>(0))
    {
        pending.extend(rows.filter_map(Result::ok));
    }
    let toks: Vec<Vec<String>> = stories.iter().map(|s| title_tokens(&s.title)).collect();
    let mut out: Vec<(usize, i64, i64, i64)> = Vec::new();
    for i in 0..stories.len() {
        if toks[i].len() < 3 {
            continue;
        }
        let set: HashSet<&String> = toks[i].iter().collect();
        for j in i + 1..stories.len() {
            if toks[j].len() < 3 {
                continue;
            }
            let (a, b) = (&stories[i], &stories[j]);
            if a.source == b.source || same_event(a, b) {
                continue;
            }
            let shared = toks[j].iter().filter(|t| set.contains(*t)).count();
            if shared < 2 {
                continue;
            }
            let key = cluster_key(&a.url, &b.url);
            if judged.contains(&key) || pending.contains(&key) {
                continue;
            }
            out.push((shared, a.published.max(b.published), a.id, b.id));
        }
    }
    out.sort_by(|x, y| y.0.cmp(&x.0).then_with(|| y.1.cmp(&x.1)));
    out.into_iter()
        .take(cap)
        .map(|(_, _, a, b)| (a, b))
        .collect()
}

/// S05: enqueue model judgments for loose-floor pairs, bounded per tick.
/// Only when the cluster strategy is model.
fn enqueue_cluster_judgments(conn: &Connection, cap: usize) -> i64 {
    let entries = config_entries();
    enqueue_cluster_judgments_with(conn, cap, &entries, now())
}

/// S05: the budget-aware enqueue core. A cluster verdict has no extractive
/// fallback, so a job that runs with a spent daily budget fails after
/// `MAX_JOB_ATTEMPTS` instead of producing anything. Peek at the remaining
/// budget (read-only; `claim_budget` still charges each run) and skip the
/// batch when it is spent, or shrink it to what the budget can serve, so the
/// scheduler stops queueing jobs that could only fail. Skipped pairs are not
/// marked failed: they stay candidates and are picked up when the budget
/// refreshes at the UTC day boundary.
fn enqueue_cluster_judgments_with(
    conn: &Connection,
    cap: usize,
    entries: &[(String, String)],
    now_ts: i64,
) -> i64 {
    if strategy_for(entries, "cluster") != "model" {
        return 0;
    }
    let remaining = task_budget_remaining(conn, "cluster", entries, now_ts);
    if remaining <= 0 {
        return 0;
    }
    let cap = match usize::try_from(remaining) {
        Ok(r) => cap.min(r),
        Err(_) => cap,
    };
    let mut enqueued = 0;
    for (a_id, b_id) in cluster_candidates(conn, cap, 250, now_ts) {
        let (Some(a), Some(b)) = (get_story(conn, a_id), get_story(conn, b_id)) else {
            continue;
        };
        let payload = cluster_key(&a.url, &b.url);
        let _ = conn.execute(
            "INSERT INTO jobs(kind,payload,created) VALUES('cluster',?1,?2)",
            params![payload, now_ts],
        );
        enqueued += 1;
    }
    i64::from(enqueued)
}

/// G15: feed cards with day dividers. `ref_day` is the frozen visit day
/// (the "Today" anchor, so sealed pages keep their dividers); `prev_day`
/// is the day of the last card rendered on the previous page, so infinite
/// scroll does not repeat a divider when a page starts mid-day. Stories
/// without a published date carry no day and break no chain.
fn render_feed_cards(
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

/// G16: the "since you were last here" digest. The top stories published
/// in `(since, until]` that the reader has neither read nor seen, ranked by
/// significance. `until` is the frozen visit time, so the digest is sealed
/// for the visit: stories arriving mid-visit join the next digest, not this
/// one. Body-less (the strip shows title and source only). Deterministic,
/// no model, no preferences — a catch-up summary, not the learned head.
fn catchup_stories(conn: &Connection, since: i64, until: i64) -> Vec<Story> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT id,url,title,summary,source,topic,lang,published,significance,independent,revision,corrected
         FROM stories
         WHERE published > ?1 AND published <= ?2
           AND NOT EXISTS (SELECT 1 FROM reads r WHERE r.story_id = stories.id AND r.revision >= stories.revision)
           AND NOT EXISTS (SELECT 1 FROM seen v WHERE v.story_id = stories.id AND v.revision >= stories.revision)
         ORDER BY significance DESC, published DESC, id DESC
         LIMIT 10",
    ) else {
        return vec![];
    };
    let rows = stmt
        .query_map(params![since, until], |r| {
            Ok(Story {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                summary: r.get(3)?,
                body: String::new(),
                source: r.get(4)?,
                topic: r.get(5)?,
                lang: r.get(6)?,
                published: r.get(7)?,
                significance: r.get(8)?,
                independent: r.get(9)?,
                revision: r.get(10)?,
                corrected: r.get::<_, i64>(11).unwrap_or(0) != 0,
            })
        })
        .ok();
    rows.map_or_default(|it| it.filter_map(Result::ok).collect())
}

/// G16: the digest strip shown above the feed on page 1 for a returning
/// reader. Quiet by design (a labelled compact list, not full cards) with
/// one catch-up action that marks the listed stories seen via `/api/seen`.
fn render_catchup(stories: &[Story], now_ts: i64) -> String {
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

fn why_clustered(s: &Story, rel: &[Story]) -> String {
    let base = why(s);
    if rel.is_empty() {
        return format!("{base} No other stored version of this event yet.");
    }
    let mut sources: HashSet<String> = HashSet::new();
    if s.independent == 1 {
        sources.insert(s.source.trim().to_lowercase());
    }
    for o in rel {
        if o.independent == 1 {
            sources.insert(o.source.trim().to_lowercase());
        }
    }
    if sources.len() <= 1 {
        format!(
            "{base} Other stored versions exist ({}), but independence is uncertain or single-source, counted once.",
            rel.len()
        )
    } else {
        format!("{base} Reported by {} independent sources.", sources.len())
    }
}

/// G6: the related list is computed once per request by the caller and
/// shared by every panel, so the lite scan runs a single time.
fn related_html(rel: &[Story]) -> String {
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

/// S02: the "The gist" panel — a grounded generated summary with the
/// passages it rests on as citations. Empty when the story's current
/// revision has no gist (never fabricate, never promise).
fn gist_html(conn: &Connection, s: &Story) -> String {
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
        for c in arr {
            let Some(excerpt) = c["excerpt"].as_str() else {
                continue;
            };
            if excerpt.trim().is_empty() {
                continue;
            }
            let _ = write!(
                cites,
                "<li><blockquote><a href=\"{url}\" target=\"_blank\" rel=\"noopener\">{excerpt}</a></blockquote></li>",
                url = esc(&s.url),
                excerpt = esc(excerpt)
            );
        }
    }
    let cites_html = if cites.is_empty() {
        String::new()
    } else {
        format!(
            "<details class=\"cites\"><summary>Passages it rests on</summary><ul>{cites}</ul></details>"
        )
    };
    format!(
        "<section class=\"panel gist\"><h2>The gist {badge}</h2><p class=\"gist-body\">{body}</p>{cites_html}</section>",
        body = esc_md(body)
    )
}

/// S03: the "How coverage differs" panel, rendered under "Other sources".
/// A stored comparison for the current revision renders with its passages;
/// related versions that are all wire copies say so and stop (no
/// manufactured balance); an eligible cluster with no comparison yet, or
/// no related versions at all, renders nothing (grounded or absent).
fn comparison_html(conn: &Connection, s: &Story, rel: &[Story]) -> String {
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
        let cites_html = if cites.is_empty() {
            String::new()
        } else {
            format!(
                "<details class=\"cites\"><summary>Passages it rests on</summary><ul>{cites}</ul></details>"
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

fn why(s: &Story) -> String {
    format!(
        "Ranked by significance {}/100 (documented impact, not your taste). From {} ({}) with {}. Revision {}.{}",
        s.significance,
        esc(&s.source),
        esc(&s.topic),
        if s.independent == 1 {
            "independent reporting recorded"
        } else {
            "independence uncertain: same text as another story, counted once"
        },
        s.revision,
        if s.corrected {
            " This revision carries a correction."
        } else {
            ""
        }
    )
}
fn listen_segments(text: &str) -> Vec<String> {
    let cleaned: String = text
        .split_whitespace()
        .filter(|w| !w.contains("://"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut out = Vec::new();
    for part in cleaned.split('.') {
        let seg = part
            .split_whitespace()
            .filter(|w| !w.starts_with('['))
            .collect::<Vec<_>>()
            .join(" ");
        let seg = seg
            .trim()
            .trim_end_matches(&['.', '!', '?'][..])
            .to_string();
        if !seg.is_empty() {
            out.push(seg);
        }
    }
    out
}
fn listen_cache_key(story_id: i64, revision: i64, voice: &str, rate: f64) -> String {
    format!("{story_id}:{revision}:{voice}:{rate:.2}")
}

/// E02: pick the sentence that actually bears the question's terms
/// (most hits, earliest on ties); None when no sentence matches.
fn best_sentence(body: &str, terms: &[String]) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for part in body.split('.') {
        let seg = part.trim();
        if seg.is_empty() || !seg.chars().next().is_some_and(char::is_alphabetic) {
            continue;
        }
        let lo = seg.to_lowercase();
        let hits = terms.iter().filter(|t| lo.contains(t.as_str())).count();
        if hits > 0 && best.as_ref().is_none_or(|(h, _)| hits > *h) {
            best = Some((hits, seg.to_string()));
        }
    }
    best.map(|(_, seg)| seg)
}

fn ask(conn: &Connection, q: &str) -> Value {
    // M-eval (docs/eval-ask-2026-12-30.md): search EVERY stored story,
    // not the feed-display pool — feed_order drops significance-0 filler
    // once >= 5 substantive stories exist, and real answers (the Gemini
    // breach stories) can score 0. Rank on content keywords so stopwords
    // ("with" matches nearly everything) cannot drown out the question.
    let terms = content_keywords(q);
    let mut scored: Vec<(usize, Story)> = load_stories_sorted(conn)
        .into_iter()
        .map(|s| {
            let hay = format!("{} {} {}", s.title, s.summary, s.body).to_lowercase();
            (terms.iter().filter(|t| hay.contains(*t)).count(), s)
        })
        .filter(|(sc, _)| *sc > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.significance.cmp(&a.1.significance)));
    // E02: abstain rather than guess on a single weak term when the
    // question had several searchable terms.
    if scored.is_empty() || (terms.len() >= 2 && scored[0].0 < 2) {
        return json!({"answer": "I could not find that in the stories currently stored. Try a word from a headline, or refresh the feed first.", "citations": []});
    }
    let best = &scored[0].1;
    let Some(sentence) = best_sentence(&best.body, &terms) else {
        return json!({"answer": "I found a likely story, but no passage in it directly addresses your question, so I am abstaining rather than guessing.", "citations": []});
    };
    // E01: only present a passage that validates at its exact offsets.
    let ev = find_evidence(&best.body, &sentence)
        .map(|(start, end)| EvidencePassage {
            story_id: best.id,
            revision: best.revision,
            start,
            end,
            excerpt: sentence.clone(),
        })
        .filter(|e| validate_evidence(&best.body, e));
    match ev {
        Some(e) => {
            let mut citations = vec![
                json!({"story_id": e.story_id, "revision": e.revision, "start": e.start, "end": e.end, "title": best.title, "url": best.url, "excerpt": e.excerpt, "checked": true}),
            ];
            let min_score = if terms.len() >= 2 { 2 } else { 1 };
            for (score, s) in scored.iter().skip(1).take(4) {
                if *score < min_score {
                    continue;
                }
                if let Some(first) = best_sentence(&s.body, &terms)
                    && let Some((st, en)) = find_evidence(&s.body, &first)
                {
                    let ev2 = EvidencePassage {
                        story_id: s.id,
                        revision: s.revision,
                        start: st,
                        end: en,
                        excerpt: first.clone(),
                    };
                    if validate_evidence(&s.body, &ev2) {
                        citations.push(json!({"story_id": s.id, "revision": s.revision, "start": st, "end": en, "title": s.title, "url": s.url, "excerpt": first, "checked": true, "related": true}));
                    }
                }
            }
            json!({"answer": format!("From the stored evidence: {}. (Extractive answer, no model used.)", sentence), "citations": citations})
        }
        None => {
            json!({"answer": "I found a likely story, but the supporting passage could not be verified at exact offsets, so I am not presenting it as checked evidence.", "citations": []})
        }
    }
}

/// E01: an evidence passage is exact: offsets into the stored body,
/// the story revision it came from, and the excerpt itself.
#[derive(Debug, Clone, PartialEq)]
struct EvidencePassage {
    story_id: i64,
    revision: i64,
    start: usize,
    end: usize,
    excerpt: String,
}

fn find_evidence(body: &str, needle: &str) -> Option<(usize, usize)> {
    let lo = body.to_lowercase();
    let nn = needle.to_lowercase();
    let start = lo.find(&nn)?;
    Some((start, start + nn.len()))
}

fn validate_evidence(body: &str, ev: &EvidencePassage) -> bool {
    ev.start <= ev.end
        && ev.end <= body.len()
        && body.get(ev.start..ev.end).is_some_and(|s| s == ev.excerpt)
}

// ---- HTML ----
fn correction_notice(conn: &Connection, s: &Story) -> String {
    if !s.corrected && s.revision <= 1 {
        return String::new();
    }
    let priors: Vec<String> = match conn.prepare("SELECT revision,title FROM story_revisions WHERE story_id=?1 ORDER BY revision DESC LIMIT 5") {
        Ok(mut st) => st.query_map([s.id], |r| {
            Ok(format!("<li>Revision {}: {}</li>", r.get::<_, i64>(0)?, esc(&r.get::<_, String>(1)?)))
        }).map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    let prior = if priors.is_empty() {
        String::new()
    } else {
        format!(
            "<details><summary>Previous version(s) preserved</summary><ul>{}</ul></details>",
            priors.join("")
        )
    };
    let changed_line = if conn
        .query_row(
            "SELECT revision FROM reads WHERE story_id=?1",
            [s.id],
            |r| r.get::<_, i64>(0),
        )
        .is_ok_and(|r| r < s.revision)
    {
        "<p class=\"note\">Changed since you read it.</p>"
    } else {
        ""
    };
    // The byline already carries a minimal "Corrected" badge; keep only the
    // changed-since-read hint and the preserved prior versions, not a second
    // explanatory card (owner feedback 2026-12-30).
    format!("{changed_line}{prior}")
}

/// Short, stable content hash used to version cached assets: a deploy changes
/// the content, so the URL changes and clients fetch the new asset right away,
/// while repeat loads with the same content hit the browser cache. Not
/// cryptographic - just a cache-buster (FNV-1a).
fn asset_version(content: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in content.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn css_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| asset_version(CSS)).as_str()
}

fn js_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| asset_version(JS)).as_str()
}

fn layout_script() -> String {
    // Pre-paint boot JS, served from /assets/boot.js (T32: no inline scripts).
    let entries = config_entries();
    let (theme, layout) = ui_defaults_from(&entries);
    format!(
        "window.__rbConfig={{theme:\"{theme}\",layout:\"{layout}\"}};(function(){{var c=window.__rbConfig||{{}};var t=localStorage.getItem('rainbow-theme')||c.theme||'system';var d=t==='dark'||(t==='system'&&matchMedia('(prefers-color-scheme: dark)').matches);document.documentElement.dataset.theme=d?'dark':'light';var q=new URLSearchParams(location.search).get('layout');if(q==='index'||q==='reading'){{localStorage.setItem('rainbow-layout',q);document.documentElement.dataset.layout=q;}}else{{document.documentElement.dataset.layout=localStorage.getItem('rainbow-layout')||c.layout||'reading';}}}})();"
    )
}
fn page(title: &str, body: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title} · Rainbow</title><link rel="icon" href="data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20viewBox='0%200%2032%2032'%3E%3Crect%20width='32'%20height='32'%20rx='7'%20fill='%2327272a'/%3E%3Crect%20x='8'%20y='10'%20width='16'%20height='4'%20rx='2'%20fill='%23fafafa'/%3E%3Crect%20x='8'%20y='18'%20width='10'%20height='4'%20rx='2'%20fill='%23a1a1aa'/%3E%3C/svg%3E"><link rel="stylesheet" href="/assets/ui.css?v={cssv}"><script src="/assets/boot.js"></script></head><body><header><a class="brand" href="/feed">Rainbow</a><nav aria-label="Main"><a href="/feed">Feed</a><a href="/topics">Topics</a><a href="/saved">Saved</a><a href="/sources">Sources</a><a href="/search">Search</a><a href="/what-changed">Changes</a><a href="/settings">Settings</a><a href="/design">Design</a></nav><div class="controls"><label class="sr" for="layout">Layout</label><select id="layout" aria-label="Layout"><option value="reading">Reading</option><option value="index">Index</option></select><label class="sr" for="theme">Theme</label><select id="theme" aria-label="Theme"><option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option></select></div></header><main>{body}</main><script src="/assets/ui.js?v={jsv}" defer></script></body></html>"#,
        title = esc(title),
        cssv = css_version(),
        jsv = js_version(),
        body = body
    )
}

/// Days since 1970-01-01 to (year, month, day); inverse of `days_from_civil`.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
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

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// G15: UTC day number (days since the epoch) for a timestamp.
fn unix_day(ts: i64) -> i64 {
    ts.div_euclid(86_400)
}

/// G15: the host's current UTC offset in seconds, read once from the
/// system clock (`date +%z`) and cached, so day dividers follow the
/// owner's lived day instead of UTC midnight. Falls back to UTC when the
/// offset cannot be read. The current offset is applied to every
/// timestamp, so a story sitting within an hour of local midnight across
/// a DST change can land on the neighbouring day; retention bounds that
/// window (docs/decisions.md 2026-12-30).
fn local_offset_secs() -> i64 {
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
fn parse_z_offset(s: &str) -> i64 {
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
fn unix_day_local(ts: i64) -> i64 {
    (ts + local_offset_secs()).div_euclid(86_400)
}

/// G15: weekday name for a UTC day number. 1970-01-01 (day 0) was a
/// Thursday, which is index 4 in a Sunday-first array, hence +4.
fn weekday_name(day: i64) -> &'static str {
    WEEKDAYS[usize::try_from((day + 4).rem_euclid(7)).unwrap_or(0)]
}

/// G15: day divider label relative to the frozen visit day: "Today",
/// "Yesterday", else "Monday, Dec 28" (year added when it differs).
fn day_label(day: i64, ref_day: i64) -> String {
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
fn relative_time(published: i64, now_ts: i64) -> String {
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
const CSS: &str = rainbow_ui::CSS;
const JS: &str = rainbow_ui::JS;
const DESIGN_JS: &str = rainbow_ui::DESIGN_JS;
const DESIGN_CSS: &str = rainbow_ui::DESIGN_CSS;
const DESIGN_STUDY: &str = include_str!("../../../docs/design-study.html");

/// Display-time cleanup for stored bodies (owner feedback 2026-12-30):
/// drop feed boilerplate (submitted-by lead-ins and trailing source or
/// provenance sentences) and, for single-line blobs, group sentences
/// into readable paragraphs. Deterministic; no model.
/// Drop HTML attribute residue that some content streams leak as plain
/// text. A few publishers emit runs like `data-chronoton-post-id="1153980"`
/// (MIT Tech Review); others leak whole `<img>` tag dumps between
/// sentences (`data-large-file="..." src="..." alt="" class="..."
/// srcset="..."`, Hechinger Report). The cleaner drops HTML attribute
/// fragments at word boundaries: an optional opening quote, one or more
/// `name="value"` runs (known media attributes or any `data-*`), and an
/// optional `/>`. A `name="` with no closing quote is a truncated run
/// (the fetch cap can cut mid-value), so the fragment extends to the end
/// of the string. The shapes do not occur in legitimate prose, so
/// everything else is kept untouched; unquoted values are left alone
/// (conservative).
fn strip_attr_residue(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut stripped = false;
    while i < bytes.len() {
        let at_boundary = i == 0 || bytes[i - 1].is_ascii_whitespace();
        if at_boundary && let Some(end) = attr_fragment_end(s, bytes, i) {
            i = end;
            stripped = true;
            // One separating space between the surrounding text.
            if i < bytes.len() && !out.is_empty() && !out.ends_with([' ', '\n', '\t']) {
                out.push(' ');
            }
            continue;
        }
        let ch = s[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    if stripped {
        out.trim_end().to_string()
    } else {
        out
    }
}

/// Known media/image attribute names whose `name="value"` runs are
/// residue. The `="` check after each name prevents prefix collisions
/// ("src" must not eat "srcset").
const ATTR_RESIDUE_NAMES: [&str; 19] = [
    "srcset",
    "src",
    "alt",
    "class",
    "width",
    "height",
    "loading",
    "decoding",
    "sizes",
    "style",
    "fetchpriority",
    "referrerpolicy",
    "ismap",
    "longdesc",
    "border",
    "hspace",
    "vspace",
    "poster",
    "preload",
];

/// Attribute name at `j`, if it is a known media attribute or `data-*`;
/// returns the offset just past the name.
fn attr_name_end(s: &str, bytes: &[u8], j: usize) -> Option<usize> {
    if s[j..].starts_with("data-") {
        let mut k = j + 5;
        while k < bytes.len()
            && (bytes[k].is_ascii_lowercase() || bytes[k].is_ascii_digit() || bytes[k] == b'-')
        {
            k += 1;
        }
        if k > j + 5 {
            return Some(k);
        }
    }
    for a in ATTR_RESIDUE_NAMES {
        if s[j..].starts_with(a) {
            return Some(j + a.len());
        }
    }
    None
}

/// End offset of an HTML attribute fragment starting at `start` (a word
/// boundary), or None when the text there is not a fragment. A fragment
/// is an optional opening quote, one or more `name="value"` runs, and an
/// optional `/>`; a quote-only `" />` counts, but a bare prose quote
/// does not. Returns None for a lone quote with no runs and no `/>`.
fn attr_fragment_end(s: &str, bytes: &[u8], start: usize) -> Option<usize> {
    let mut j = start;
    let mut quote = false;
    if j < bytes.len() && bytes[j] == b'"' {
        j += 1;
        quote = true;
    }
    let mut runs = 0;
    loop {
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        let Some(ne) = attr_name_end(s, bytes, j) else {
            break;
        };
        if !(ne + 1 < bytes.len() && bytes[ne] == b'=' && bytes[ne + 1] == b'"') {
            break;
        }
        runs += 1;
        if let Some(close) = s[ne + 2..].find('"') {
            j = ne + 2 + close + 1;
        } else {
            // Truncated run: the fragment extends to the end of the string.
            j = bytes.len();
            break;
        }
    }
    if runs == 0 && !quote {
        return None;
    }
    // An optional trailing `/>` closes the fragment; without it a
    // quote-only match is just a prose quote.
    let mut k = j;
    while k < bytes.len() && bytes[k].is_ascii_whitespace() {
        k += 1;
    }
    if s[k..].starts_with("/>") {
        k += 2;
    } else if runs == 0 {
        return None;
    }
    Some(k)
}

/// Trailing feed-placeholder runs: link labels some feeds leave as the
/// last words of an otherwise real body (Ars Technica's "Read full
/// article Comments", Lemmy/Disqus embeds' "Disqus comments", a bare
/// "Comments" on a Lobsters text post). Only exact known runs at the very
/// end, as a standalone word run, are dropped; prose that merely contains
/// these words is untouched, and a run that reads as part of a phrase
/// ("...about the Disqus comments") is kept too.
fn strip_trailing_placeholder(b: &str) -> String {
    // Longer runs first so "... read full article comments" is not
    // partially eaten by the bare " comments" rule.
    const RUNS: [&str; 3] = [
        " disqus comments",
        " read full article comments",
        " comments",
    ];
    // Runs that would make the phrase grammatically attached rather than
    // an orphan label; a run preceded by one of these words is kept.
    const ATTACHED: [&str; 13] = [
        "the", "a", "an", "its", "our", "your", "their", "these", "those", "about", "for", "of",
        "on",
    ];
    let low = b.to_lowercase();
    for run in RUNS {
        if !low.ends_with(run) {
            continue;
        }
        // Each run carries its own leading space, so matching one at the
        // very end already requires a whitespace boundary before the run's
        // words; a glued "…products.Read full article Comments" does not
        // match at all and stays.
        let at = b.len() - run.len();
        let before = b[..at].trim_end();
        if run == " comments" {
            // Bare run: only an orphan word after a complete sentence, so
            // "Join the Comments"-style ambiguity stays.
            if !(before.ends_with('.') || before.ends_with('!') || before.ends_with('?')) {
                continue;
            }
        } else if let Some(word) = before.split_whitespace().next_back() {
            let w = word
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            if ATTACHED.contains(&w.as_str()) {
                continue;
            }
        }
        return before.to_string();
    }
    b.to_string()
}

/// WordPress/Feedburner publisher credit: a body ending in "The post
/// <title> appeared first on <site>." (or "The article …") repeats the
/// headline and names the publisher; it is not article text. Drop that
/// trailing credit whole — including when an HN-style "— Read the rest"
/// label sits in front of it, and when an internal title boundary ("…Red
/// Dot? appeared first on…") would otherwise split it — but only when the
/// credit truly ends the body, so a mid-body mention is kept.
fn strip_trailing_publisher_credit(b: &str) -> String {
    const MARKER: &str = "appeared first on";
    const LEADS: [&str; 3] = ["The post ", "The article ", "Read the rest"];
    let Some(marker) = b.rfind(MARKER) else {
        return b.to_string();
    };
    // Trailing only: the credit is "<site>." with nothing after it.
    let tail = b[marker..].trim_end();
    let Some(dot) = tail.rfind('.') else {
        return b.to_string();
    };
    if dot + 1 != tail.len() {
        return b.to_string();
    }
    let site = tail[MARKER.len()..dot].trim();
    // A site name never carries a sentence terminator; if it does, the
    // marker sits mid-body ("...appeared first on arXiv. More prose...")
    // and this is not a trailing credit.
    if site.is_empty()
        || site.chars().count() > 60
        || site.contains('.')
        || site.contains('!')
        || site.contains('?')
    {
        return b.to_string();
    }
    // The boilerplate region starts at the lead-in nearest the credit,
    // bounded to a compact title; an HN-style "Read the rest" label between
    // the content and the lead-in is the region start.
    let before = &b[..marker];
    let mut cut: Option<usize> = None;
    for lead in LEADS {
        if let Some(pos) = before.rfind(lead)
            && marker - pos <= 300
        {
            cut = Some(cut.map_or(pos, |c: usize| c.min(pos)));
        }
    }
    let Some(cut) = cut else {
        return b.to_string();
    };
    let pre = b[..cut].trim_end();
    // Drop a trailing em-dash/hyphen label separator ("…face. —").
    let pre = pre
        .strip_suffix('—')
        .or_else(|| pre.strip_suffix('-'))
        .map_or(pre, |p| p.trim_end());
    // Boundary safety: the content must end at a sentence/paragraph
    // boundary, not be glued mid-prose.
    if let Some(lastc) = pre.chars().next_back()
        && !matches!(
            lastc,
            '.' | '!' | '?' | '\n' | '\r' | '"' | ')' | ']' | '\'' | '*'
        )
    {
        return b.to_string();
    }
    pre.to_string()
}

/// Feed trailer: "Read more of this story at <site>." as the final
/// sentence (Slashdot's RSS adds it to every item). It points at the
/// publisher's own page, which the story already links via "Open
/// original", so the trailing sentence drops — but only when it truly
/// ends the body and the site part is a plain name.
fn strip_trailing_read_more_at(b: &str) -> String {
    const MARKER: &str = "read more of this story at";
    // ASCII-only marker: a byte-wise case-insensitive scan keeps byte
    // offsets valid (to_lowercase can change string length on Unicode).
    let m = MARKER.as_bytes();
    let hay = b.as_bytes();
    if m.len() > hay.len() {
        return b.to_string();
    }
    let mut pos: Option<usize> = None;
    for i in 0..=(hay.len() - m.len()) {
        if hay[i..i + m.len()].eq_ignore_ascii_case(m) {
            pos = Some(i);
        }
    }
    let Some(pos) = pos else {
        return b.to_string();
    };
    // Trailing only: "<site>." with nothing after it.
    let tail = b[pos..].trim_end();
    if !tail.ends_with('.') {
        return b.to_string();
    }
    let site = tail[MARKER.len()..tail.len() - 1].trim();
    if site.is_empty() || site.chars().count() > 60 || site.contains('.') {
        return b.to_string();
    }
    let pre = b[..pos].trim_end();
    let pre = pre
        .strip_suffix('—')
        .or_else(|| pre.strip_suffix('-'))
        .map_or(pre, |p| p.trim_end());
    if let Some(lastc) = pre.chars().next_back()
        && !matches!(
            lastc,
            '.' | '!' | '?' | '\n' | '\r' | '"' | ')' | ']' | '\'' | '*'
        )
    {
        return b.to_string();
    }
    pre.to_string()
}

fn readable_body(body: &str, title: &str) -> String {
    let mut b = strip_attr_residue(body).trim().to_string();
    // Hacker News and Lobsters describe a link submission with a bare
    // "Comments" placeholder (a link to the discussion, no article text);
    // strip_tags leaves just the word, which used to render as junk prose
    // above the "Open original" button. Treat it as empty so the story
    // shows the clean link-only state. Exact match only, so legitimate
    // sentences that merely contain the word "comments" are untouched.
    if b.eq_ignore_ascii_case("comments") {
        return String::new();
    }
    // Politico video items store "<title> lead image" (the item's h3 plus
    // the image caption) as the entire body and summary: a repeated
    // headline and a caption, no article text. Only that exact shape is
    // dropped, so prose mentioning a lead image is kept.
    if !title.trim().is_empty() && b.eq_ignore_ascii_case(&format!("{} lead image", title.trim())) {
        return String::new();
    }
    // Reddit/HN-style lead-in: "submitted by x to y 5 points | 0 comments".
    if b.to_lowercase().starts_with("submitted by")
        && let Some(i) = b.to_lowercase().find(" comments")
        && i < 250
    {
        b = b[i + 9..].trim_start().to_string();
        // The boilerplate carries the article link; the story page already
        // offers "Open original", so the bare URL drops too, whether it
        // leads real text or is the entire remainder (link-only posts like
        // Lemmy submissions would otherwise render as a raw link block).
        // Lemmy image posts lead with the URL in www. form; same boilerplate.
        if b.starts_with("http") || b.starts_with("www.") {
            b = match b.find(char::is_whitespace) {
                Some(j) => b[j..].trim_start().to_string(),
                None => String::new(),
            };
        }
    }
    // Trailing placeholder link labels on an otherwise real body.
    b = strip_trailing_placeholder(&b);
    // Trailing WordPress/Feedburner publisher credit ("The post <title>
    // appeared first on <site>."), optionally behind an HN "Read the rest"
    // label; it repeats the headline and names the publisher.
    b = strip_trailing_publisher_credit(&b);
    // Trailing "Read more of this story at <site>." feed trailer.
    b = strip_trailing_read_more_at(&b);
    // Trailing provenance sentences: "Source: X", "From X via …",
    // anything mentioning "this rss feed".
    let mut kept: Vec<String> = Vec::new();
    for s in split_sentences(&b) {
        let low = s.trim_start().to_lowercase();
        if low.starts_with("source:") {
            // "Source: <url> <real content>" is a link-style credit with
            // no terminator before the next clause (split_sentences only
            // breaks on . ! ?), so dropping the whole "sentence" would eat
            // the content too. Drop only the credit prefix when what
            // follows the URL starts a substantial clause; a prose citation
            // ("Source: Paper Title Via Journal") is provenance in full.
            let after = s.trim_start()["source:".len()..].trim_start();
            let first = after.split_whitespace().next().unwrap_or("");
            let url_like =
                first.contains('/') || first.starts_with("http") || first.starts_with("www.");
            if url_like {
                let rest = after
                    .split_once(char::is_whitespace)
                    .map_or("", |(_, r)| r)
                    .trim();
                if rest.chars().count() >= 20 {
                    kept.push(rest.to_string());
                }
            }
            continue;
        }
        if (low.starts_with("from ") && low.contains("via"))
            || low.starts_with("submitted by")
            || low.contains("this rss feed")
        {
            continue;
        }
        kept.push(s.trim().to_string());
    }
    // Trailing link labels: from the end, drop "Read more: <headline>"
    // related-link labels and "click here" pointers (Chalkbeat's "Click
    // here to continue reading.", Spin's "To see our running list ...,
    // click here."). The story page already links the original; a label
    // mid-body is real instruction and stays.
    while let Some(last) = kept.last() {
        let low = last.to_lowercase();
        let bare = low.trim_end_matches('.').trim_end();
        if low.starts_with("read more:")
            || bare.ends_with("click here")
            || bare == "click here to continue reading"
        {
            kept.pop();
        } else {
            break;
        }
    }
    b = kept.join(" ");
    // Single-line blob: regroup sentences into paragraphs of up to three
    // sentences, never leaving a stub.
    if !b.contains('\n') && b.chars().count() > 500 {
        let mut paras: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut count = 0;
        for s in split_sentences(&b) {
            let t = s.trim();
            if t.is_empty() {
                continue;
            }
            cur.push_str(t);
            cur.push(' ');
            count += 1;
            if count == 3 || cur.chars().count() > 450 {
                paras.push(cur.trim().to_string());
                cur.clear();
                count = 0;
            }
        }
        if count > 0 {
            paras.push(cur.trim().to_string());
        }
        b = paras.join("\n\n");
    }
    b
}

/// Stored text that is entirely feed boilerplate: a placeholder-only
/// story (HN/Lobsters "Comments", a Politico video item's "<title> lead
/// image") has no article prose, and nothing to ground figures or a
/// timeline on, so those panels stay empty instead of mining the
/// placeholder for numbers and dates.
fn placeholder_only(s: &Story) -> bool {
    readable_body(&s.body, &s.title).trim().is_empty()
        && readable_body(&s.summary, &s.title).trim().is_empty()
}

/// The timeline reads the body only; a body that is entirely feed
/// boilerplate has no dated article sentences to mine. Mining the
/// placeholder would invent dates from the headline (a Politico video
/// item's "<title> lead image" once yielded a "2028" timeline entry).
fn story_timeline(s: &Story) -> String {
    timeline_list_html(&story_timeline_entries(s))
}

/// The publisher's summary, cleaned like the body (boilerplate out) and
/// limited to its first paragraph, so decks and card fallbacks read the
/// same as the story page.
fn clean_summary(s: &Story) -> String {
    readable_body(&s.summary, &s.title)
        .split("\n\n")
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// The deck for a story: the cleaned summary, or empty when it just
/// repeats the body's opening (feeds whose description *is* the lead), so
/// the same sentence is never shown twice.
fn deck_summary(s: &Story, full_body: &str) -> String {
    let summary = clean_summary(s);
    let body_open = readable_body(full_body, &s.title)
        .split("\n\n")
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if summary.trim().is_empty()
        || body_open.starts_with(summary.trim())
        || summary.trim().starts_with(&body_open)
    {
        String::new()
    } else {
        summary
    }
}

/// Wrap bare http(s) URLs in real links. Input must already be escaped;
/// the escaped form is valid inside href.
fn linkify_urls(escaped: &str) -> String {
    let mut out = String::new();
    let mut rest = escaped;
    while !rest.is_empty() {
        let hit = ["https://", "http://"]
            .iter()
            .filter_map(|p| rest.find(p).map(|i| (i, *p)))
            .min_by_key(|&(i, _)| i);
        let Some((i, _)) = hit else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let end = after.find(char::is_whitespace).unwrap_or(after.len());
        let url = &after[..end];
        out.push_str("<a href=\"");
        out.push_str(url);
        out.push_str("\">");
        out.push_str(url);
        out.push_str("</a>");
        rest = &after[end..];
    }
    out
}

/// U01: render stored body as real paragraphs (blank-line split;
/// "# " lines become headings), escaping everything first.
fn paragraphs(body: &str) -> String {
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

fn meta_line(s: &Story, now_ts: i64, changed: bool) -> String {
    let mut parts = vec![esc(&s.source)];
    if changed {
        parts.push("Changed since you read it".to_string());
    } else if s.corrected {
        parts.push("corrected".to_string());
    }
    let when = relative_time(s.published, now_ts);
    if !when.is_empty() {
        parts.push(when);
    }
    format!(
        "<p class=\"meta\">{}</p>",
        parts
            .iter()
            .map(|p| esc(p))
            .collect::<Vec<_>>()
            .join("<span class=\"dot\">·</span>")
    )
}

/// Compact card: headline, one quiet meta line (source and time only),
/// summary in Reading, and quiet Save/Listen actions. Topic, revision,
/// significance and the Why sentence stay in the story view where they
/// answer a question instead of repeating on every row. When a story has a
/// stored gist for its current revision, that grounded line leads the card
/// (truncated tighter); the publisher's summary is the fallback.
fn card_inner(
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
        "<article class=\"card{lead_cls}\" id=\"story-{id}\" data-action=\"open-sheet\" data-id=\"{id}\"><h2><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a></h2>{meta}{lede}<div class=\"acts\">{save_btn}<button class=\"ghost\" data-action=\"listen\" data-id=\"{id}\">Listen</button></div></article>",
        lead_cls = if lead { " lead" } else { "" },
        id = s.id,
        title = esc(&s.title),
        meta = meta_line(s, now_ts, changed),
        lede = lede,
        save_btn = save_btn,
    )
}
#[cfg(test)]
fn card_with(s: &Story, now_ts: i64, lead: bool) -> String {
    card_inner(s, now_ts, lead, false, None, false)
}
#[cfg(test)]
fn card_with_gist(s: &Story, now_ts: i64, lead: bool, gist: Option<&str>) -> String {
    card_inner(s, now_ts, lead, false, gist, false)
}

/// Stored gists for the given stories at their current revision, for the
/// card ledes. One batched query; a corrected story (revision bump) simply
/// has no entry and falls back to the publisher's summary.
fn gists_for(conn: &Connection, ids: &[i64]) -> std::collections::HashMap<i64, String> {
    let mut out = std::collections::HashMap::new();
    if ids.is_empty() {
        return out;
    }
    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT story_summaries.story_id, story_summaries.body FROM story_summaries JOIN stories ON stories.id = story_summaries.story_id AND stories.revision = story_summaries.revision WHERE story_summaries.story_id IN ({placeholders})"
    );
    if let Ok(mut st) = conn.prepare(&sql) {
        let params: Vec<&dyn rusqlite::ToSql> =
            ids.iter().map(|id| id as &dyn rusqlite::ToSql).collect();
        if let Ok(rows) = st.query_map(params.as_slice(), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        }) {
            for row in rows.flatten() {
                out.insert(row.0, row.1);
            }
        }
    }
    out
}
fn saved_ids(conn: &Connection) -> Vec<i64> {
    conn.prepare("SELECT story_id FROM saved ORDER BY saved_at DESC")
        .ok()
        .map_or_default(|mut st| {
            st.query_map([], |r| r.get::<usize, i64>(0))
                .map_or_default(|it| it.filter_map(Result::ok).collect())
        })
}
fn save_story(conn: &Connection, id: i64) -> bool {
    if get_story(conn, id).is_none() {
        return false;
    }
    conn.execute(
        "INSERT OR IGNORE INTO saved(story_id,saved_at) VALUES(?1,?2)",
        params![id, now()],
    )
    .is_ok()
}
fn record_feedback(conn: &Connection, sid: i64, kind: &str) -> bool {
    if ![
        "useful",
        "not-useful",
        "too-many",
        "error",
        "worth-it",
        "not-worth-it",
    ]
    .contains(&kind)
    {
        return false;
    }
    let recent: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM feedback WHERE story_id=?1 AND kind=?2 AND created>=?3",
            params![sid, kind, now() - 60],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if recent > 0 {
        return false;
    }
    let _ = conn.execute(
        "INSERT INTO feedback(story_id,kind,created) VALUES(?1,?2,?3)",
        params![sid, kind, now()],
    );
    let _ = conn.execute(
        "INSERT INTO diary(version,kind,topic,prev,new,text,created) VALUES((SELECT COALESCE(MAX(version),0)+1 FROM diary),'feedback','','','',?1,?2)",
        params![format!("Feedback: story {sid} marked {kind}"), now()],
    );
    true
}
fn unsave_story(conn: &Connection, id: i64) {
    let _ = conn.execute("DELETE FROM saved WHERE story_id=?1", [id]);
}
/// T31: feed pager with Previous and Next links.
fn pager_html(pg: usize, has_next: bool) -> String {
    let mut links = Vec::new();
    if pg > 1 {
        links.push(format!(
            "<a class=\"btn\" href=\"/feed?page={}\">Previous page</a>",
            pg - 1
        ));
    }
    if has_next {
        links.push(format!(
            "<a class=\"btn next\" href=\"/feed?page={}\">Next page</a>",
            pg + 1
        ));
    }
    if links.is_empty() {
        String::new()
    } else {
        format!("<p class=\"pager\">{}</p>", links.join(" "))
    }
}

/// I07: every status the server can emit gets a real reason phrase.
/// The old map returned "Error" for 400/403/500, breaking clients
/// that parse the status line.
fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        302 => "Found",
        303 => "See Other",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

/// I07/T32: all responses carry a CSP and nosniff. No 'unsafe-inline':
/// CSS/JS are external assets under /assets/, all actions use
/// data-action delegation in ui.js, and the pre-paint boot script is
/// served from /assets/boot.js.
const SECURITY_HEADERS: &str = "Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nPermissions-Policy: camera=(), microphone=(), geolocation=()\r\n";

fn respond_redirect(stream: &mut TcpStream, location: &str) {
    let header = format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\n{SECURITY_HEADERS}Cache-Control: no-cache\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    let _ = stream.write_all(header.as_bytes());
}

fn respond_with_extra(
    stream: &mut TcpStream,
    status: u16,
    ctype: &str,
    body: &str,
    extra_headers: &str,
) {
    // G11: HTML/JSON/text must never be cached, so a phone's back/reload
    // never shows a stale visit. Asset routes pass their own Cache-Control
    // (immutable / short max-age) and keep it; everything else defaults to
    // no-cache.
    let cache = if extra_headers.contains("Cache-Control") {
        ""
    } else {
        "Cache-Control: no-cache\r\n"
    };
    let header = format!(
        "HTTP/1.1 {status} {}\r\n{SECURITY_HEADERS}{cache}{extra_headers}Content-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status_reason(status),
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if head_only() {
        return;
    }
    let _ = stream.write_all(body.as_bytes());
}
fn respond(stream: &mut TcpStream, status: u16, ctype: &str, body: &str) {
    respond_with_extra(stream, status, ctype, body, "");
}
/// T05: read one line without ever buffering more than `max` bytes.
/// Returns Ok(None) at EOF, Err if a line exceeds the limit or is not
/// newline-terminated within it.
fn read_limited_line<R: BufRead>(reader: &mut R, max: usize) -> Result<Option<String>, ()> {
    let mut buf = Vec::new();
    let n = reader
        .by_ref()
        .take((max + 1) as u64)
        .read_until(b'\n', &mut buf)
        .map_err(|_| ())?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > max || !buf.ends_with(b"\n") {
        return Err(());
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

type ParsedRequest = (String, String, String, HashMap<String, String>);
fn parse_request(stream: &mut TcpStream) -> Result<Option<ParsedRequest>, ()> {
    let Ok(clone) = stream.try_clone() else {
        return Ok(None);
    };
    let mut reader = BufReader::new(clone);
    let Some(line) = read_limited_line(&mut reader, MAX_LINE_BYTES)? else {
        return Ok(None);
    };
    let mut parts = line.split_whitespace();
    let Some(method) = parts.next().map(str::to_string) else {
        return Err(());
    };
    let Some(target) = parts.next().map(str::to_string) else {
        return Err(());
    };
    let mut headers: HashMap<String, String> = HashMap::new();
    let mut count = 0;
    loop {
        let Some(line) = read_limited_line(&mut reader, MAX_LINE_BYTES)? else {
            return Err(());
        };
        if line == "\r\n" || line == "\n" {
            break;
        }
        count += 1;
        if count > MAX_HEADERS {
            return Err(());
        }
        let mut kv = line.splitn(2, ':');
        if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        } else {
            return Err(());
        }
    }
    // G9: chunked bodies are never parsed (only Content-Length is read), so
    // refuse them explicitly rather than ignoring the framing. This also
    // removes the Content-Length/Transfer-Encoding smuggling ambiguity.
    if headers.contains_key("transfer-encoding") {
        return Err(());
    }
    let mut body = String::new();
    if let Some(n) = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if n > 1_000_000 {
            return Err(());
        }
        let mut buf = vec![0u8; n];
        if reader.read_exact(&mut buf).is_err() {
            return Err(());
        }
        body = String::from_utf8_lossy(&buf).into_owned();
    }
    Ok(Some((method, target, body, headers)))
}
fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(hi), Some(lo)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        if b[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(b[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// Exact local-host check: a Host name must be literally localhost or a
/// parsed loopback/private IP address. Prefix matching would accept
/// attacker-controlled names like `127.attacker.example`.
fn is_local_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let Ok(ip) = host.parse::<std::net::IpAddr>() else {
        return false;
    };
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private(),
        std::net::IpAddr::V6(v6) => v6.is_loopback(),
    }
}

/// Host header without its optional port, handling `[IPv6]:port`.
fn host_without_port(raw: &str) -> String {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix('[') {
        return rest.split(']').next().unwrap_or("").to_string();
    }
    raw.split(':').next().unwrap_or("").to_string()
}

fn query_params(target: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    if let Some(q) = target.split_once('?').map(|p| p.1) {
        for pair in q.split('&') {
            let mut kv = pair.splitn(2, '=');
            m.insert(
                url_decode(kv.next().unwrap_or("")),
                url_decode(kv.next().unwrap_or("")),
            );
        }
    }
    m
}

fn respond_not_found(stream: &mut TcpStream, _path: &str) {
    let body = page(
        "Not found",
        "<div class=\"page-head\"><h1 class=\"page-title\">Not found</h1></div><p class=\"empty\">Nothing lives at this address. <a href=\"/feed\">Back to the feed</a> or <a href=\"/search\">search</a>.</p>",
    );
    respond(stream, 404, "text/html; charset=utf-8", &body);
}

#[allow(clippy::too_many_lines)]
fn handle(stream: &mut TcpStream) {
    let (method, target, body, headers) = match parse_request(stream) {
        Ok(Some(v)) => v,
        Ok(None) => return,
        Err(()) => {
            respond(stream, 400, "text/plain; charset=utf-8", "bad request");
            return;
        }
    };
    HEAD_ONLY.with(|c| c.set(method == "HEAD"));
    // X01: assets from a non-loopback peer need a live pairing code.
    let peer_local = match stream.peer_addr() {
        Ok(a) => a.ip().is_loopback(),
        Err(_) => false,
    };
    // I07: Host must be loopback or a private LAN address; POST Origin,
    // when present, must match the full Host authority including port
    // (blocks cross-site and cross-port mutation).
    let host_header = headers
        .get("host")
        .map_or_else(String::new, |h| h.trim().to_string());
    let host = host_without_port(&host_header);
    if !is_local_host(&host) {
        respond(stream, 403, "text/plain", "forbidden host");
        return;
    }
    if method == "POST"
        && let Some(origin) = headers.get("origin")
    {
        let authority = origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
            .and_then(|rest| rest.split('/').next());
        if !authority.is_some_and(|a| a.eq_ignore_ascii_case(&host_header)) {
            respond(stream, 403, "text/plain", "forbidden origin");
            return;
        }
    }
    let path = target.split('?').next().unwrap_or("/").to_string();
    // LAN safety: only GET/HEAD read; mutations POST only. Host is
    // enforced above (I07): loopback or private LAN only, POST Origin
    // must match Host.
    // T04: one SQLite connection per request; WAL + busy_timeout lets
    // readers and short writes proceed while a model call is in flight.
    let conn = open_db();
    if method == "GET" || method == "HEAD" {
        if path == "/assets/ui.css" {
            respond_with_extra(
                stream,
                200,
                "text/css; charset=utf-8",
                CSS,
                "Cache-Control: public, max-age=31536000, immutable\r\n",
            );
            return;
        }
        if path == "/assets/ui.js" {
            respond_with_extra(
                stream,
                200,
                "text/javascript; charset=utf-8",
                JS,
                "Cache-Control: public, max-age=31536000, immutable\r\n",
            );
            return;
        }
        if path == "/assets/design.js" {
            respond_with_extra(
                stream,
                200,
                "text/javascript; charset=utf-8",
                DESIGN_JS,
                "Cache-Control: public, max-age=300\r\n",
            );
            return;
        }
        if path == "/assets/design.css" {
            respond_with_extra(
                stream,
                200,
                "text/css; charset=utf-8",
                DESIGN_CSS,
                "Cache-Control: public, max-age=300\r\n",
            );
            return;
        }
        if path == "/assets/boot.js" {
            respond_with_extra(
                stream,
                200,
                "text/javascript; charset=utf-8",
                &layout_script(),
                "Cache-Control: public, max-age=300\r\n",
            );
            return;
        }
        if path == "/healthz" {
            respond(stream, 200, "text/plain", "ok");
            return;
        }
        if path == "/" || path == "/feed" {
            let params = query_params(&target);
            // Topic browse view (improvements task): ?topic=<t> lists one
            // topic in the learned feed order; a browse list, not sealed.
            if let Some(topic) = params.get("topic").filter(|t| !t.is_empty()) {
                let pg = params
                    .get("page")
                    .and_then(|p| p.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                let html = page(
                    &format!("Feed · {topic}"),
                    &topic_feed_html(&conn, topic, pg, now()),
                );
                respond(stream, 200, "text/html; charset=utf-8", &html);
                return;
            }
            let pg: usize = params
                .get("page")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1)
                .max(1);
            let entries = config_entries();
            let (_, _, refresh_secs) = scheduler_config(&entries);
            let refresh_secs = i64::try_from(refresh_secs).unwrap_or(600);
            // Resume: an anchor in the active visit jumps to its page. If the
            // story is no longer in the visit (read or merged), keep the
            // story anchor by opening its page; unknown ids fall through.
            if let Some(anchor) = params.get("anchor").and_then(|v| v.parse::<i64>().ok()) {
                if let Some((visit_ids, _)) = active_visit(&conn)
                    && let Some(page_no) = anchor_page(&visit_ids, anchor)
                {
                    respond_redirect(stream, &format!("/feed?page={page_no}"));
                    return;
                }
                if let Some(story) = get_story(&conn, anchor) {
                    respond_redirect(stream, &format!("/story/{}", story.id));
                    return;
                }
            }
            // Explicit refresh starts a new visit immediately (read-aware).
            // Reject cross-site browser fetches; this GET mutates the visit.
            if params.contains_key("refresh") && params.get("page").is_none_or(|p| p == "1") {
                if headers
                    .get("sec-fetch-site")
                    .is_some_and(|s| s.eq_ignore_ascii_case("cross-site"))
                {
                    respond(stream, 403, "text/plain", "forbidden cross-site refresh");
                    return;
                }
                let _ = ensure_visit(&conn, now(), 0, true);
                warm_head_jobs(&conn);
                respond_redirect(stream, "/feed");
                return;
            }
            // A clean visit to page 1 starts/recomposes the visit after the
            // refresh window when the unseen ordering changed. Later pages
            // always slice the same frozen visit ordering and never change.
            if pg == 1
                && !params.contains_key("anchor")
                && ensure_visit(&conn, now(), refresh_secs, false)
            {
                warm_head_jobs(&conn);
            } else if active_visit(&conn).is_none() {
                let _ = ensure_visit(&conn, now(), 0, true);
                warm_head_jobs(&conn);
            }
            let (visit_ids, visit_created) = active_visit(&conn).unwrap_or_default();
            let ids = visit_page_ids(&visit_ids, pg);
            let stories = load_stories_by_ids(&conn, &ids);
            // G15: day dividers follow the host's local day (the reader's
            // lived day) anchored to the frozen visit, so a sealed page
            // keeps its dividers; the previous page's last day keeps
            // infinite scroll consistent when a page starts mid-day.
            let ref_day = unix_day_local(visit_created);
            let prev_day = if pg > 1 {
                visit_ids
                    .get((pg - 1).saturating_mul(PAGE_SIZE).saturating_sub(1))
                    .and_then(|id| {
                        conn.query_row("SELECT published FROM stories WHERE id=?1", [*id], |r| {
                            r.get::<_, i64>(0)
                        })
                        .ok()
                        .filter(|p| *p > 0)
                        .map(unix_day_local)
                    })
            } else {
                None
            };
            let cards = render_feed_cards(&conn, &stories, now(), ref_day, prev_day);
            // G16: "Since you were last here" digest. Page 1 only, and only
            // for a returning reader (a prior visit anchored `since`). It is
            // bounded by the frozen visit time so the page stays sealed;
            // stories arriving mid-visit join the next digest, not this one.
            let catchup = if pg == 1 {
                let since = visit_since(&conn);
                if since > 0 {
                    render_catchup(&catchup_stories(&conn, since, visit_created), now())
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            let db_stories: i64 = conn
                .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
                .unwrap_or(0);
            let state = exhaustion_state(usize::try_from(db_stories).unwrap_or(0), ids.len());
            let (empty, exhausted) = match state {
                "empty" => (
                    "<p class=\"empty\">No stories yet. Run <code>rainbow ingest</code> or add a source. The feed fills progressively.</p>".to_string(),
                    String::new(),
                ),
                "past-end" if pg == 1 && visit_ids.is_empty() => (
                    String::new(),
                    "<p class=\"note\">You are caught up. New stories will appear here as they arrive. <button class=\"ghost\" data-action=\"reset-reading\">Show all stories again</button></p>".to_string(),
                ),
                "past-end" => (
                    String::new(),
                    "<p class=\"note\">You have reached the end of the current feed. New stories appear on page 1.</p>".to_string(),
                ),
                _ => (String::new(), String::new()),
            };
            let next = pager_html(
                pg,
                ids.len() == PAGE_SIZE && pg * PAGE_SIZE < visit_ids.len(),
            );
            let html = page("Feed", &format!("{catchup}{empty}{exhausted}{cards}{next}"));
            respond(stream, 200, "text/html; charset=utf-8", &html);
            return;
        }
        if let Some(rest) = path.strip_prefix("/api/research/")
            && let Ok(id) = rest.parse::<i64>()
        {
            if let Some(v) = research_result(&conn, id) {
                respond(stream, 200, "application/json", &v.to_string());
            } else {
                let queued: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM jobs WHERE kind='research' AND payload=?1 AND status IN ('queued','leased')",
                        [id.to_string()],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                respond(
                    stream,
                    200,
                    "application/json",
                    &json!({"status": if queued > 0 { "queued" } else { "none" }}).to_string(),
                );
            }
            return;
        }

        if let Some(rest) = path.strip_prefix("/media/")
            && let Ok(id) = rest.parse::<i64>()
        {
            if !peer_local {
                let presented = headers
                    .get("authorization")
                    .and_then(|h| h.strip_prefix("Bearer "))
                    .map(str::to_string)
                    .or_else(|| {
                        headers.get("cookie").and_then(|c| {
                            c.split(';').find_map(|kv| {
                                kv.trim().strip_prefix("rainbow_pair=").map(str::to_string)
                            })
                        })
                    });
                if !presented.is_some_and(|c| pairing_valid(&conn, &c)) {
                    respond(stream, 403, "text/plain", "pairing required for assets");
                    return;
                }
            }
            let row: Option<(String, String)> = conn
                .query_row(
                    "SELECT path,kind FROM assets WHERE id=?1 AND licensed=1",
                    [id],
                    |r| Ok((r.get::<usize, String>(0)?, r.get::<usize, String>(1)?)),
                )
                .ok();
            if let Some((rel, kind)) = row
                && safe_asset_rel(&rel)
                && let Ok(file) = std::fs::File::open(data_dir().join("assets").join(&rel))
            {
                let len = file.metadata().map_or(0, |m| m.len());
                let header = format!(
                    "HTTP/1.1 200 OK\r\n{SECURITY_HEADERS}Content-Type: {}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n",
                    media_content_type(&kind),
                );
                let _ = stream.write_all(header.as_bytes());
                if !head_only() {
                    // Stream in bounded chunks: never load a whole video into RAM.
                    let mut reader = std::io::BufReader::new(file);
                    let mut buf = vec![0u8; 64 * 1024];
                    loop {
                        match reader.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if stream.write_all(&buf[..n]).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                }
                return;
            }
            respond_not_found(stream, &path);
            return;
        }
        if let Some(rest) = path.strip_prefix("/api/story/")
            && let Ok(id) = rest.parse::<i64>()
            && let Some(s) = get_story(&conn, id)
        {
            let full_body = display_body(&conn, &s);
            // G6: one cached SAME set and one related-list scan for the
            // whole request instead of a full-body store reload per panel.
            let same = model_same_set(&conn);
            let rel = related_versions_same(&conn, &s, &same);
            let full_text = has_full_article(&conn, s.id);
            let paras: Vec<String> = readable_body(&full_body, &s.title)
                .split("\n\n")
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .map(plain_text)
                .collect();
            respond(
                stream,
                200,
                "application/json",
                &json!({
                    "id": s.id,
                    "title": s.title,
                    "source": s.source,
                    "topic": s.topic,
                    "revision": s.revision,
                    "corrected": s.corrected,
                    "summary": deck_summary(&s, &full_body),
                    "full_text": full_text,
                    "published": s.published,
                    "published_ago": relative_time(s.published, now()),
                    "paragraphs": paras,
                    "url": s.url,
                    "why": why_clustered(&s, &rel),
                    "research": research_result(&conn, s.id),
                    "others": rel.iter()
                        .map(|o| json!({
                            "id": o.id, "title": o.title, "source": o.source,
                            "revision": o.revision, "corrected": o.corrected, "url": o.url
                        }))
                        .collect::<Vec<_>>(),
                    "figures": figures_html_for_story(&conn, &s),
                    "timeline": story_timeline(&s),
                    "notice": correction_notice(&conn, &s),
                    "assets": assets_html(&conn, s.id),
                    "gist": summary_for(&conn, s.id, s.revision),
                    "comparison": comparison_for(&conn, s.id, s.revision),
                    "gist_html": gist_html(&conn, &s),
                    "comparison_html": comparison_html(&conn, &s, &rel)
                })
                .to_string(),
            );
            return;
        }
        if let Some(rest) = path.strip_prefix("/story/")
            && let Ok(id) = rest.parse::<i64>()
            && let Some(s) = get_story(&conn, id)
        {
            let full_body = display_body(&conn, &s);
            // G6: one cached SAME set and one related-list scan for the
            // whole request.
            let same = model_same_set(&conn);
            let rel = related_versions_same(&conn, &s, &same);
            let deck_src = deck_summary(&s, &full_body);
            let deck = if deck_src.is_empty() {
                String::new()
            } else {
                format!("<p class=\"deck\">{}</p>", esc(&deck_src))
            };
            let when = relative_time(s.published, now());
            let when_html = if when.is_empty() {
                String::new()
            } else {
                format!("<span>{}</span>", esc(&when))
            };
            let badge = if s.corrected {
                "<span class=\"badge\">Corrected</span>"
            } else {
                ""
            };
            let related = related_html(&rel);
            let gist = gist_html(&conn, &s);
            let comparison = comparison_html(&conn, &s, &rel);
            let why_text = why_clustered(&s, &rel);
            let html = page(
                &s.title,
                &format!(
                    "<article class=\"article\"><p class=\"kicker\"><a href=\"/feed\">← Feed</a><span class=\"sep\">·</span><a href=\"/feed?topic={topic_href}\">{topic}</a></p><h1>{title}</h1>{deck}<div class=\"byline\"><span class=\"src\">{source}</span>{when_html}<span>revision {rev}</span>{badge}</div>{notice}{assets}{gist}{comparison}{timeline}<div class=\"prose\">{paras}</div>{figures}{related}<div class=\"reader-actions\"><a class=\"btn primary\" href=\"{url}\" target=\"_blank\" rel=\"noopener\">Open original <span aria-hidden=\"true\">↗</span></a><button class=\"btn\" data-action=\"save\" data-id=\"{id}\">Save</button><button class=\"btn\" data-action=\"story-listen\" data-id=\"{id}\">Listen</button></div><section class=\"panel\"><h2>Was this useful?</h2><div class=\"feedback-row\"><button class=\"btn\" data-action=\"feedback\" data-id=\"{id}\" data-kind=\"useful\">More like this</button><button class=\"btn\" data-action=\"feedback\" data-id=\"{id}\" data-kind=\"not-useful\">Less like this</button><button class=\"btn\" data-action=\"feedback\" data-id=\"{id}\" data-kind=\"too-many\">Too many like it</button></div><p class=\"note\">Show more or less of <strong>{topic}</strong>: <button class=\"ghost\" data-action=\"topic-weight\" data-topic=\"{topic_js}\" data-delta=\"1\">More</button> <button class=\"ghost\" data-action=\"topic-weight\" data-topic=\"{topic_js}\" data-delta=\"-1\">Less</button></p><div id=\"fb-ans\"></div></section><details class=\"panel\"><summary>Why this story?</summary><p class=\"why\">{why}</p></details><section class=\"panel\"><h2>Ask about this story</h2><form data-action=\"ask\"><input id=\"q\" aria-label=\"Question about this story\" placeholder=\"What should I know?\" required><button>Ask</button></form><div id=\"ans\"></div></section><section class=\"panel\"><h2>Go deeper</h2><p><button class=\"btn\" data-action=\"research\">Gather related evidence</button></p><div id=\"res\">{research_initial}</div></section></article>",
                    title = esc(&s.title),
                    source = esc(&s.source),
                    topic = esc(&s.topic),
                    topic_href = url_encode(&s.topic),
                    rev = s.revision,
                    when_html = when_html,
                    badge = badge,
                    deck = deck,
                    url = esc(&s.url),
                    paras = paragraphs(&readable_body(&full_body, &s.title)),
                    notice = correction_notice(&conn, &s),
                    assets = assets_html(&conn, s.id),
                    timeline = story_timeline(&s),
                    why = why_text,
                    figures = figures_html_for_story(&conn, &s),
                    related = related,
                    comparison = comparison,
                    gist = gist,
                    research_initial = research_result(&conn, s.id).map_or_default(|r| esc(r
                        .get("answer")
                        .and_then(Value::as_str)
                        .unwrap_or(""))),
                    topic_js = esc_js(&s.topic),
                    id = s.id,
                ),
            );
            respond(stream, 200, "text/html; charset=utf-8", &html);
            return;
        }
        if path == "/topics" {
            let tiles = topic_tiles(&conn);
            let mut cards = String::new();
            for (t, n, latest_id, latest) in &tiles {
                use std::fmt::Write as _;
                let _ = write!(
                    cards,
                    "<div class=\"topic-tile\"><a class=\"t-name\" href=\"/feed?topic={}\">{}</a><span class=\"t-count\">{} {}</span>{}",
                    url_encode(t),
                    esc(t),
                    n,
                    if *n == 1 { "story" } else { "stories" },
                    if *latest_id > 0 && !latest.is_empty() {
                        format!(
                            "<a class=\"t-latest\" href=\"/story/{latest_id}\">{}</a>",
                            esc(latest)
                        )
                    } else {
                        String::new()
                    }
                );
                cards.push_str("</div>");
            }
            let body = if cards.is_empty() {
                "<p class=\"empty\">No topics yet. Add sources, then ingest.</p>".to_string()
            } else {
                format!(
                    "<div class=\"page-head\"><h1 class=\"page-title\">Topics</h1><p>browse the feed by topic; counts are live stories</p></div><div class=\"topic-grid\">{cards}</div>"
                )
            };
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Topics", &body),
            );
            return;
        }
        if path == "/search" {
            let params = query_params(&target);
            let q = params.get("q").cloned().unwrap_or_default();
            let terms = keywords(&q);
            // G14: 1-based page number; saturating math keeps a huge
            // page= value from overflowing.
            let page_num = params
                .get("page")
                .and_then(|p| p.parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            // Rank the whole match set (capped), then paginate the id
            // list so only one page of rows is ever loaded.
            let ranked: Vec<i64> = if q.trim().is_empty() {
                vec![]
            } else {
                let fts = search_fts(&conn, &q, SEARCH_RANK_CAP);
                if fts.is_empty() {
                    let emb: Vec<i64> = search_ranked(&conn, &q, EMBEDDING_MODEL, SEARCH_RANK_CAP)
                        .into_iter()
                        .filter(|id| {
                            // Hashed embeddings can share a random bucket with
                            // an unrelated query and return junk "matches" when
                            // FTS found nothing. Keep an embedding fallback hit
                            // only when the story actually contains a query term.
                            get_story(&conn, *id).is_some_and(|s| {
                                let hay =
                                    format!("{} {} {}", s.title, s.summary, s.body).to_lowercase();
                                terms.iter().any(|t| hay.contains(t))
                            })
                        })
                        .collect();
                    if emb.is_empty() {
                        load_stories(&conn)
                            .into_iter()
                            .filter(|s| {
                                let hay =
                                    format!("{} {} {}", s.title, s.summary, s.body).to_lowercase();
                                terms.iter().any(|t| hay.contains(t))
                            })
                            .map(|s| s.id)
                            .collect()
                    } else {
                        emb
                    }
                } else {
                    fts
                }
            };
            let total = ranked.len();
            let total_pages = total.div_ceil(SEARCH_PAGE_SIZE);
            let start = (page_num - 1).saturating_mul(SEARCH_PAGE_SIZE);
            let page_ids: &[i64] = if start < total {
                &ranked[start.min(total)..total.min(start + SEARCH_PAGE_SIZE)]
            } else {
                &[]
            };
            let results = stories_for_ranked_ids(&conn, page_ids);
            let now_ts = now();
            let result_ids: Vec<i64> = results.iter().map(|s| s.id).collect();
            let gists = gists_for(&conn, &result_ids);
            let reads = read_map(&conn);
            let mut cards = String::new();
            for s in &results {
                let snip = safe_snippet(&s.body, &terms, 60);
                cards.push_str(
                    &card_inner(
                        s,
                        now_ts,
                        false,
                        false,
                        gists.get(&s.id).map(String::as_str),
                        changed_since_read(&reads, s),
                    )
                    .replace(
                        "</article>",
                        &format!("<p class=\"snippet\">{snip}</p></article>"),
                    ),
                );
            }
            // G14: honest count line (total matches, not just this page)
            // and a page indicator when there is more than one page.
            let summary_line = if q.trim().is_empty() {
                "Search titles, summaries and full text.".to_string()
            } else {
                let base = if total >= SEARCH_RANK_CAP {
                    format!("{SEARCH_RANK_CAP}+ result(s)")
                } else {
                    format!("{total} result(s)")
                };
                if total_pages > 1 {
                    format!("{base}, page {page_num} of {total_pages}")
                } else {
                    base
                }
            };
            // G14: Next/Previous controls, only when they go somewhere.
            let mut pager = String::new();
            if total_pages > 1 {
                if page_num > 1 {
                    let _ = std::fmt::Write::write_fmt(
                        &mut pager,
                        format_args!(
                            "<a class=\"btn\" href=\"/search?q={}&page={}\">Previous</a> ",
                            esc(&q),
                            page_num - 1
                        ),
                    );
                }
                if page_num < total_pages {
                    let _ = std::fmt::Write::write_fmt(
                        &mut pager,
                        format_args!(
                            "<a class=\"btn\" href=\"/search?q={}&page={}\">Next</a>",
                            esc(&q),
                            page_num + 1
                        ),
                    );
                }
            }
            let pager_html = if pager.is_empty() {
                String::new()
            } else {
                format!("<div class=\"pager\">{pager}</div>")
            };
            let html = page(
                "Search",
                &format!(
                    "<div class=\"page-head\"><h1 class=\"page-title\">Search</h1><p>{summary_line}</p></div><form class=\"search-form\" method=\"get\"><input name=\"q\" value=\"{q}\" placeholder=\"Search stored stories\" aria-label=\"Search\"><button>Search</button></form>{cards}{pager_html}",
                    q = esc(&q),
                ),
            );
            respond(stream, 200, "text/html; charset=utf-8", &html);
            return;
        }
        if path == "/saved" {
            let ids = saved_ids(&conn);
            // Saved stories are kept regardless of feed filler filtering
            // (significance 0 stories can be saved from search) and stay in
            // saved order (newest saved first).
            let saved_stories: Vec<Story> = load_stories_by_ids(&conn, &ids);
            let cards = if saved_stories.is_empty() {
                "<p class=\"empty\">Nothing saved yet. Open a story and press Save, or press <kbd>s</kbd> on a card.</p>".to_string()
            } else {
                let now_ts = now();
                let saved_gists = gists_for(
                    &conn,
                    &saved_stories.iter().map(|s| s.id).collect::<Vec<i64>>(),
                );
                let reads = read_map(&conn);
                let mut out = String::new();
                for (i, s) in saved_stories.iter().enumerate() {
                    out.push_str(&card_inner(
                        s,
                        now_ts,
                        i == 0,
                        true,
                        saved_gists.get(&s.id).map(String::as_str),
                        changed_since_read(&reads, s),
                    ));
                }
                out
            };
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page(
                    "Saved",
                    &format!(
                        "<div class=\"page-head\"><h1 class=\"page-title\">Saved</h1><p><span id=\"saved-count\">{}</span> saved</p></div>{cards}",
                        saved_stories.len()
                    ),
                ),
            );
            return;
        }
        if path == "/design" {
            respond(stream, 200, "text/html; charset=utf-8", DESIGN_STUDY);
            return;
        }
        if path == "/what-changed" {
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("What changed", &diary_html(&conn)),
            );
            return;
        }
        if path == "/pair" {
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Pair", &pair_page_html()),
            );
            return;
        }
        if path == "/sources" {
            let body = sources_html(&conn);
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Sources", &body),
            );
            return;
        }
        if path == "/sources/export" {
            let xml = opml_export(&conn);
            respond(stream, 200, "text/x-opml; charset=utf-8", &xml);
            return;
        }
        if path == "/preferences" {
            let body = preferences_html(&conn);
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Preferences", &body),
            );
            return;
        }
        if path == "/settings" {
            let body = settings_html();
            respond(
                stream,
                200,
                "text/html; charset=utf-8",
                &page("Settings", &body),
            );
            return;
        }
        if path == "/api/sources" {
            let list: Vec<Value> = match conn
                .prepare("SELECT id,name,url,topic,enabled,last_status,last_checked FROM sources ORDER BY name")
            {
                Ok(mut st) => st
                    .query_map([], |r| {
                        Ok(json!({
                            "id": r.get::<_, i64>(0)?,
                            "name": r.get::<_, String>(1)?,
                            "url": r.get::<_, String>(2)?,
                            "topic": r.get::<_, String>(3)?,
                            "enabled": r.get::<_, i64>(4)? != 0,
                            "last_status": r.get::<_, String>(5).unwrap_or_default(),
                            "last_checked": r.get::<_, i64>(6).unwrap_or(0)
                        }))
                    })
                    .map_or_default(|it| it.filter_map(Result::ok).collect()),
                Err(_) => Vec::new(),
            };
            respond(
                stream,
                200,
                "application/json",
                &json!({"sources": list}).to_string(),
            );
            return;
        }
        if path == "/api/preferences" {
            let list: Vec<Value> =
                match conn.prepare("SELECT topic,weight FROM preferences ORDER BY topic") {
                    Ok(mut st) => st
                        .query_map([], |r| {
                            Ok(json!({
                                "topic": r.get::<_, String>(0)?,
                                "weight": r.get::<_, i64>(1)?
                            }))
                        })
                        .map_or_default(|it| it.filter_map(Result::ok).collect()),
                    Err(_) => Vec::new(),
                };
            respond(
                stream,
                200,
                "application/json",
                &json!({"preferences": list}).to_string(),
            );
            return;
        }
        if path == "/api/saved" {
            let ids = saved_ids(&conn);
            respond(
                stream,
                200,
                "application/json",
                &json!({"ids": ids}).to_string(),
            );
            return;
        }
        if path == "/api/trends" {
            let stories = load_stories(&conn);
            let trends: Vec<Value> = detect_trends(&stories)
                .iter()
                .map(|(t, n, srcs)| json!({"topic": t, "stories": n, "sources": srcs}))
                .collect();
            respond(
                stream,
                200,
                "application/json",
                &json!({"trends": trends}).to_string(),
            );
            return;
        }
        respond_not_found(stream, &path);
        return;
    }
    if method == "POST" {
        let Ok(v) = serde_json::from_str::<Value>(&body) else {
            respond(
                stream,
                400,
                "application/json",
                "{\"error\":\"invalid json\"}",
            );
            return;
        };
        if let Some(rest) = path.strip_prefix("/api/listen/")
            && let Ok(id) = rest.parse::<i64>()
        {
            let Some(s) = get_story(&conn, id) else {
                respond_not_found(stream, &path);
                return;
            };
            let _ = conn.execute_batch("CREATE TABLE IF NOT EXISTS listen_cache(key TEXT PRIMARY KEY, segments TEXT NOT NULL);");
            // Cache partitioned by story, revision, voice and rate.
            let key = listen_cache_key(s.id, s.revision, "default", 1.0);
            let cached: Option<String> = conn
                .query_row(
                    "SELECT segments FROM listen_cache WHERE key=?1",
                    params![key],
                    |r| r.get(0),
                )
                .ok();
            let segments = if let Some(v) = cached {
                v
            } else {
                let segs = listen_segments(&format!("{} {}", s.title, s.body));
                let v = serde_json::to_string(&segs).unwrap_or_else(|_| "[]".into());
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO listen_cache(key,segments) VALUES(?1,?2)",
                    params![key, v],
                );
                v
            };
            respond(
                stream,
                200,
                "application/json",
                &format!(
                    "{{\"story_id\":{},\"revision\":{},\"segments\":{}}}",
                    s.id, s.revision, segments
                ),
            );
            return;
        }
        match path.as_str() {
            "/api/sources/add" => {
                let name = v.get("name").and_then(Value::as_str).unwrap_or("");
                let url = v.get("url").and_then(Value::as_str).unwrap_or("");
                let topic = v.get("topic").and_then(Value::as_str).unwrap_or("world");
                match add_source_row(&conn, name, url, topic) {
                    Ok(added) => respond(
                        stream,
                        200,
                        "application/json",
                        &json!({"ok": true, "added": added}).to_string(),
                    ),
                    Err(e) => respond(
                        stream,
                        400,
                        "application/json",
                        &json!({"error": e}).to_string(),
                    ),
                }
            }
            "/api/sources/toggle" => {
                let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                let enabled = v.get("enabled").and_then(Value::as_bool);
                if toggle_source(&conn, id, enabled) {
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"source not found\"}",
                    );
                }
            }
            "/api/sources/delete" => {
                let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                if delete_source(&conn, id) {
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"source not found\"}",
                    );
                }
            }
            "/api/sources/import" => {
                let xml = v.get("opml").and_then(Value::as_str).unwrap_or("");
                if xml.trim().is_empty() {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"opml required\"}",
                    );
                } else {
                    let res = install_opml(&conn, xml);
                    respond(
                        stream,
                        200,
                        "application/json",
                        &json!({
                            "ok": true,
                            "added": res.inserted,
                            "rejected": res.rejected,
                            "capped": res.capped
                        })
                        .to_string(),
                    );
                }
            }
            "/api/preference/remove" => {
                if let Some(topic) = v.get("topic").and_then(Value::as_str) {
                    remove_preference(&conn, topic.trim());
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"topic required\"}",
                    );
                }
            }
            "/api/read" => {
                let Some(id) = v.get("story_id").and_then(Value::as_i64) else {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"story_id required\"}",
                    );
                    return;
                };
                if let Some(s) = get_story(&conn, id) {
                    mark_read(&conn, id, s.revision, now());
                    respond(
                        stream,
                        200,
                        "application/json",
                        &json!({"ok": true, "revision": s.revision}).to_string(),
                    );
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"story not found\"}",
                    );
                }
            }
            "/api/save" => {
                let Some(id) = v.get("story_id").and_then(Value::as_i64) else {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"story_id required\"}",
                    );
                    return;
                };
                let already: bool = conn
                    .query_row("SELECT COUNT(*) FROM saved WHERE story_id=?1", [id], |r| {
                        r.get::<_, i64>(0)
                    })
                    .is_ok_and(|n| n > 0);
                if save_story(&conn, id) {
                    if !already {
                        let _ = record_feedback(&conn, id, "useful");
                    }
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"story not found\"}",
                    );
                }
            }
            "/api/unsave" => {
                if let Some(id) = v.get("story_id").and_then(Value::as_i64) {
                    unsave_story(&conn, id);
                }
                respond(stream, 200, "application/json", "{\"ok\":true}");
            }
            "/api/feedback" => {
                let kind = v.get("kind").and_then(Value::as_str).unwrap_or("");
                if ![
                    "useful",
                    "not-useful",
                    "too-many",
                    "error",
                    "worth-it",
                    "not-worth-it",
                ]
                .contains(&kind)
                {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"invalid kind\"}",
                    );
                    return;
                }
                let sid = v.get("story_id").and_then(Value::as_i64).unwrap_or(-1);
                let _ = record_feedback(&conn, sid, kind);
                respond(stream, 200, "application/json", "{\"ok\":true}");
            }
            "/api/topic/adjust" => {
                if let (Some(topic), Some(delta)) = (
                    v.get("topic").and_then(Value::as_str),
                    v.get("delta").and_then(Value::as_i64),
                ) {
                    let cur: i64 = conn
                        .query_row(
                            "SELECT weight FROM preferences WHERE topic=?1",
                            [topic],
                            |r| r.get(0),
                        )
                        .unwrap_or(0);
                    set_preference(&conn, topic, (cur + delta).clamp(-5, 5));
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        400,
                        "application/json",
                        "{\"error\":\"topic and delta required\"}",
                    );
                }
            }
            "/api/diary/undo" => {
                let id = v.get("id").and_then(Value::as_i64).unwrap_or(0);
                if undo_diary(&conn, id) {
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                } else {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"nothing to undo\"}",
                    );
                }
            }
            "/api/learning/reset" => {
                reset_learned_state(&conn);
                respond(stream, 200, "application/json", "{\"ok\":true}");
            }
            "/api/reading/reset" => {
                let _ = conn.execute("DELETE FROM reads", []);
                let _ = conn.execute("DELETE FROM seen", []);
                let _ = conn.execute("DELETE FROM feed_visit", []);
                respond(stream, 200, "application/json", "{\"ok\":true}");
            }
            "/api/seen" => {
                let mut marked = 0;
                if let Some(ids) = v.get("ids").and_then(Value::as_array) {
                    for id in ids.iter().filter_map(Value::as_i64).take(200) {
                        if let Some(s) = get_story(&conn, id) {
                            mark_seen(&conn, id, s.revision, now());
                            marked += 1;
                        }
                    }
                } else if let Some(id) = v.get("story_id").and_then(Value::as_i64)
                    && let Some(s) = get_story(&conn, id)
                {
                    mark_seen(&conn, id, s.revision, now());
                    marked = 1;
                }
                respond(
                    stream,
                    200,
                    "application/json",
                    &json!({"ok": true, "marked": marked}).to_string(),
                );
            }
            "/api/prefer" => {
                if let (Some(topic), Some(weight)) = (
                    v.get("topic").and_then(Value::as_str),
                    v.get("weight").and_then(Value::as_i64),
                ) {
                    set_preference(&conn, topic, weight);
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                    return;
                }
                respond(
                    stream,
                    400,
                    "application/json",
                    "{\"error\":\"topic and weight required\"}",
                );
            }
            "/api/pair" => {
                let allowed = PAIR_RATE
                    .lock()
                    .is_ok_and(|mut g| pair_rate_allowed(&mut g, now()));
                if !allowed {
                    respond(
                        stream,
                        429,
                        "application/json",
                        "{\"error\":\"too many pairing attempts; wait a minute\"}",
                    );
                    return;
                }
                let code = v.get("code").and_then(Value::as_str).unwrap_or("");
                if consume_pairing(&conn, code) {
                    // G10: fail closed — if the random source is unavailable,
                    // refuse instead of minting a guessable session cookie.
                    match issue_session(&conn) {
                        Some(token) => {
                            let cookie = format!(
                                "Set-Cookie: rainbow_pair={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000\r\n"
                            );
                            respond_with_extra(
                                stream,
                                200,
                                "application/json",
                                "{\"ok\":true}",
                                &cookie,
                            );
                        }
                        None => respond(
                            stream,
                            503,
                            "application/json",
                            "{\"error\":\"random source unavailable\"}",
                        ),
                    }
                } else {
                    respond(
                        stream,
                        403,
                        "application/json",
                        "{\"error\":\"pairing code expired or revoked\"}",
                    );
                }
            }
            "/api/ask" => {
                let q = v.get("question").and_then(Value::as_str).unwrap_or("");
                let mut ans = ask(&conn, q);
                let entries = config_entries();
                let (strategy, mut fallback) = resolve_strategy(&entries, &conn, "ask", now());
                if strategy == "model" {
                    // Grounded only: the model sees validated excerpts and
                    // citations stay the extractive ones. Any failure falls
                    // back to the extractive answer, never to invention.
                    if let (Some(pr), Some((_, sys))) =
                        (provider_for(&entries, "ask"), prompt_for("ask"))
                    {
                        let evidence: Vec<String> = ans
                            .get("citations")
                            .and_then(Value::as_array)
                            .map_or_default(|cs| {
                                cs.iter()
                                    .filter_map(|c| c.get("excerpt").and_then(Value::as_str))
                                    .map(str::to_string)
                                    .collect()
                            });
                        if evidence.is_empty() {
                            fallback = Some("no validated evidence to ground model answer");
                        } else if let Some(reply) = chat_completion(
                            &pr.endpoint,
                            &pr.model,
                            sys,
                            &format!("Question: {q}\nEvidence:\n{}", evidence.join("\n")),
                        ) {
                            if let Some(obj) = ans.as_object_mut() {
                                obj.insert("answer".into(), Value::String(reply));
                            }
                        } else {
                            fallback = Some("model call failed");
                        }
                    }
                }
                if let Some(obj) = ans.as_object_mut() {
                    obj.insert(
                        "strategy".into(),
                        Value::String(
                            if fallback.is_some() && strategy == "model" {
                                "extractive"
                            } else {
                                strategy
                            }
                            .into(),
                        ),
                    );
                    if let Some(reason) = fallback {
                        obj.insert("fallback".into(), Value::String(reason.into()));
                    }
                }
                respond(stream, 200, "application/json", &ans.to_string());
            }
            "/api/research" => {
                let id = v.get("story_id").and_then(Value::as_i64).unwrap_or(0);
                if get_story(&conn, id).is_none() {
                    respond(
                        stream,
                        404,
                        "application/json",
                        "{\"error\":\"story not found\"}",
                    );
                    return;
                }
                let job = enqueue_research(&conn, id);
                respond(
                    stream,
                    200,
                    "application/json",
                    &json!({"queued": true, "story_id": id, "job": job, "status": "queued"})
                        .to_string(),
                );
            }
            _ => respond(stream, 404, "application/json", "{\"error\":\"not found\"}"),
        }
        return;
    }
    respond(stream, 405, "text/plain", "method not allowed");
}

/// T07: article fetching is opt-in and bounded per ingest run.
fn article_fetch_config(entries: &[(String, String)]) -> (bool, usize) {
    let enabled = config_value(entries, "fetch.articles.enabled")
        .is_some_and(|v| v == "true" || v == "1" || v == "yes");
    let max = config_value(entries, "fetch.articles.max_per_ingest")
        .and_then(|v| v.parse::<usize>().ok())
        .map_or(5, |v| v.clamp(0, 20));
    (enabled, max)
}

/// Backlog drain (2026-12-30): jobs per scheduler tick for full articles
/// of visible thin stories. Default 5 (same order as the per-ingest cap);
/// 0 disables. The first-come first-served ingest budget only ever fetches
/// the first stories inserted per run, so a measured 125 visible (sig > 0)
/// stories with < 160-char feed bodies had no article and no retry path.
fn article_backlog_config(entries: &[(String, String)]) -> usize {
    config_value(entries, "fetch.articles.backlog_per_tick")
        .and_then(|v| v.parse::<usize>().ok())
        .map_or(5, |v| v.clamp(0, 20))
}

/// Enqueue up to `budget` article jobs for the most visible stories that
/// have a thin feed body (< 160 chars, the same floor the summary and
/// cluster paths use) and no `article_texts` row yet (success or failure:
/// one attempt per story, failures included). Most significant first, so
/// the drain works on stories readers actually see.
fn enqueue_thin_article_fetches(conn: &Connection, budget: usize) -> i64 {
    if budget == 0 {
        return 0;
    }
    let mut enqueued = 0;
    // The synthetic fixture source is excluded: its stories are the learning
    // yardstick with non-resolvable fixture.rainbow.local URLs, so a fetch
    // could only ever fail and would just pollute article_texts with failure
    // rows for fake URLs. Same source-name filter the yardstick comparison
    // uses.
    if let Ok(mut st) = conn.prepare(
        "SELECT id FROM stories
         WHERE LENGTH(body) < 160 AND significance > 0
           AND source <> 'Fixture Wire (synthetic)'
           AND id NOT IN (SELECT story_id FROM article_texts)
         ORDER BY significance DESC, published DESC, id DESC
         LIMIT ?1",
    ) && let Ok(rows) = st
        .query_map(params![i64::try_from(budget).unwrap_or(i64::MAX)], |r| {
            r.get::<_, i64>(0)
        })
        .map(|it| it.filter_map(Result::ok).collect::<Vec<i64>>())
    {
        for id in rows {
            enqueue_job(conn, "article", &id.to_string());
            enqueued += 1;
        }
    }
    enqueued
}

fn write_article_success(
    conn: &Connection,
    story_id: i64,
    url: &str,
    body: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO article_texts(story_id,body,url,fetched,error) VALUES(?1,?2,?3,?4,'') ON CONFLICT(story_id) DO UPDATE SET body=excluded.body,url=excluded.url,fetched=excluded.fetched,error=''",
        params![story_id, body, url, now()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}
fn write_article_failure(
    conn: &Connection,
    story_id: i64,
    url: &str,
    error: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO article_texts(story_id,body,url,fetched,error) VALUES(?1,'',?2,?3,?4) ON CONFLICT(story_id) DO UPDATE SET fetched=excluded.fetched,error=excluded.error WHERE article_texts.body=''",
        params![story_id, url, now(), error],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}
fn store_article_success(conn: &Connection, story_id: i64, url: &str, body: &str) {
    let _ = write_article_success(conn, story_id, url, body);
}
fn store_article_failure(conn: &Connection, story_id: i64, url: &str, error: &str) {
    let _ = write_article_failure(conn, story_id, url, error);
}
fn fetch_article_text(url: &str) -> Result<String, String> {
    check_url(url)?;
    match fetch_url(url, ingest_limits().0) {
        Ok(html) => extract_article(&html).ok_or_else(|| "no clean article text found".to_string()),
        Err(e) => Err(e.to_string()),
    }
}
fn article_body(conn: &Connection, story_id: i64) -> Option<String> {
    conn.query_row(
        "SELECT body FROM article_texts WHERE story_id=?1 AND body<>''",
        [story_id],
        |r| r.get::<_, String>(0),
    )
    .ok()
}
fn has_full_article(conn: &Connection, story_id: i64) -> bool {
    article_body(conn, story_id).is_some()
}
fn display_body(conn: &Connection, s: &Story) -> String {
    article_body(conn, s.id).unwrap_or_else(|| s.body.clone())
}

/// Fetch and store article text for one story when the opt-in is on.
/// Returns true when full text became available (or was already stored).
fn maybe_fetch_article(conn: &Connection, story_id: i64, url: &str) -> bool {
    if has_full_article(conn, story_id) {
        return true;
    }
    match fetch_article_text(url) {
        Ok(text) => {
            store_article_success(conn, story_id, url, &text);
            true
        }
        Err(e) => {
            store_article_failure(conn, story_id, url, &e);
            false
        }
    }
}

fn ingest_limits() -> (u64, usize) {
    ingest_limits_from(&config_entries())
}

/// True when a story exists that was stored after the page-1 seal (its id
/// is higher than every pinned id). Drives head recompose on visit/schedule.
/// Enqueue synthesis jobs for the freshly composed head immediately, so a
/// new visit does not wait for the next scheduler tick to get gists/notes.
fn warm_head_jobs(conn: &Connection) {
    let _ = enqueue_head_summaries(conn, 10);
    let _ = enqueue_head_comparisons(conn, 10);
    let _ = enqueue_visible_summaries(conn, 20);
    let _ = enqueue_visit_comparisons(conn, 10);
}

fn spawn_scheduler(stop: Arc<AtomicBool>) {
    let entries = config_entries();
    let (enabled, interval, _) = scheduler_config(&entries);
    // The backlog drain rides the owner's article-fetch master switch:
    // fetch.articles.enabled = false stops both the per-ingest fetches and
    // the drain (2026-12-30).
    let (articles_enabled, backlog) = {
        let (en, _) = article_fetch_config(&entries);
        (en, article_backlog_config(&entries))
    };
    if !enabled {
        return;
    }
    std::thread::spawn(move || {
        loop {
            for _ in 0..interval {
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            // Conditional ingest on its own connection so network work
            // never holds the serving connection's lock.
            let _ = cmd_ingest(&[]);
            let conn = open_db();
            let mut ran = 0;
            // G13: the owner carries this process's pid so a shutdown can
            // requeue exactly the leases it still holds.
            let owner = format!("scheduler:{}", std::process::id());
            while ran < 20 && run_one_job(&conn, &owner, now()).is_some() {
                ran += 1;
            }
            // The head is recomposed on the reader's clean visit, never by
            // the scheduler: a visit's pages must stay frozen underfoot.
            let upkeep = maintenance_tick(&conn, now());
            let pruned = auto_prune_if_due(&conn, now());
            let (rev_stubbed, rev_dropped) = bound_revisions_if_due(&conn, now());
            let gists = enqueue_visible_summaries(&conn, 30);
            let comparisons = enqueue_visit_comparisons(&conn, 20);
            let saved_gists = enqueue_saved_summaries(&conn, 5);
            let clusters = enqueue_cluster_judgments(&conn, 10);
            let articles = if articles_enabled {
                enqueue_thin_article_fetches(&conn, backlog)
            } else {
                0
            };
            let jobs_pruned = prune_finished_jobs(&conn, now());
            // G18: weekly live-DB integrity pass between drills.
            if let Some(msg) = weekly_quick_check(&conn, now()) {
                println!("scheduler: {msg}");
            }
            // Regular maintenance telemetry: run the same detection pass the
            // `rainbow health` command uses and log anything it finds, so a
            // stalled source, stuck lease or exhausted budget shows up in the
            // journal without anyone asking.
            let issues = health_checks(&conn, now());
            for issue in &issues {
                println!(
                    "scheduler: health [{}] {}: {}",
                    issue.severity, issue.area, issue.message
                );
            }
            println!(
                "scheduler: tick done, jobs={ran}, upkeep={upkeep}, auto_pruned={pruned}, rev_stubbed={rev_stubbed}, rev_orphans_dropped={rev_dropped}, gist_jobs={gists}, comparison_jobs={comparisons}, saved_gist_jobs={saved_gists}, cluster_jobs={clusters}, article_jobs={articles}, jobs_pruned={jobs_pruned}"
            );
        }
    });
}

fn serve(bind: &str) {
    let conn = open_db();
    seed(&conn);
    drop(conn);
    let listener =
        TcpListener::bind(bind).unwrap_or_else(|e| err_exit(&format!("bind {bind}: {e}")));
    println!(
        "Rainbow listening on http://{bind}/  (use this machine's LAN address from another device)"
    );
    let stop = Arc::new(AtomicBool::new(false));
    // G13: catch SIGTERM/SIGINT so a deploy drains instead of dying
    // mid-job. The flag is checked by the accept loop below and by the
    // scheduler/worker threads, which stop within a second.
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        if signal_hook::flag::register(sig, Arc::clone(&stop)).is_err() {
            eprintln!("rainbow: cannot install a {sig} handler; shutdown will be abrupt");
        }
    }
    spawn_scheduler(Arc::clone(&stop));
    spawn_job_worker(Arc::clone(&stop));
    let active = Arc::new(AtomicUsize::new(0));
    // G13: non-blocking accept so the stop flag can end the loop; the
    // short sleep only happens while no connection is pending, so
    // request latency is unchanged.
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|e| err_exit(&format!("set_nonblocking: {e}")));
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok((mut s, _addr)) = listener.accept() else {
            // WouldBlock (nothing pending) or a transient error: retry.
            std::thread::sleep(std::time::Duration::from_millis(25));
            continue;
        };
        let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
        let _ = s.set_write_timeout(Some(std::time::Duration::from_secs(10)));
        let _ = s.set_nodelay(true);
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            let _ = s.write_all(
                b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            continue;
        }
        let guard = Arc::clone(&active);
        std::thread::spawn(move || {
            handle(&mut s);
            guard.fetch_sub(1, Ordering::SeqCst);
        });
    }
    // G13: bounded drain — let in-flight requests finish, then move on.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while active.load(Ordering::SeqCst) > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    // G13: hand back any lease this process still holds so the next
    // process resumes the work immediately instead of waiting out the
    // 60 s lease expiry (and the health check never sees a stuck lease).
    let conn = open_db();
    let (requeued, failed) = requeue_leases(&conn, &format!(":{}", std::process::id()), now());
    if requeued + failed > 0 {
        println!("shutdown: requeued {requeued} lease(s), failed {failed} (attempts exhausted)");
    }
    println!("shutdown: drained and exited");
}
/// T14: safe default config with an opt-in local model example.
const DEFAULT_CONFIG_TEMPLATE: &str = "# Rainbow local config (defaults are safe)\n[ui]\ntheme = \"auto\"\nlayout = \"reading\"\n\n[ingest]\n# 0 recomposes the fresh head on every clean visit/reload; positive = minimum gap in seconds.\nhead_refresh_secs = 0\n\n# Retention: stories older than this many days are pruned once a day (saved kept). 0 disables.\n[retention]\nstory_days = 30\n\n# Optional local model provider (loopback only; extractive fallback stays when unreachable or the daily budget is spent). Local Qwen4 setups use daily_limit = \"500\" per task; code default is 10.\n# [agent]\n# ask.strategy = \"model\"\n# research.strategy = \"model\"\n# figures.strategy = \"model\"\n# summary.strategy = \"model\"\n# comparison.strategy = \"model\"\n# cluster.strategy = \"model\"\n# [model.ask]\n# endpoint = \"http://127.0.0.1:9292/v1\"\n# [model.research]\n# endpoint = \"http://127.0.0.1:9292/v1\"\n# [model.figures]\n# endpoint = \"http://127.0.0.1:9292/v1\"\n# [model.summary]\n# endpoint = \"http://127.0.0.1:9292/v1\"\n# [model.comparison]\n# endpoint = \"http://127.0.0.1:9292/v1\"\n# [model.cluster]\n# endpoint = \"http://127.0.0.1:9292/v1\"\n\n# Optional full-article download where a feed only carries the description (opt-in; SSRF-guarded, size-capped, one attempt per story). backlog_per_tick drains full articles for visible thin stories each scheduler tick; 0 disables.\n# [fetch]\n# articles.enabled = \"false\"\n# articles.max_per_ingest = \"5\"\n# articles.backlog_per_tick = \"5\"\n";

fn cmd_init() {
    let conn = open_db();
    seed(&conn);
    if !data_dir().join("config.toml").exists() {
        let _ = std::fs::write(data_dir().join("config.toml"), DEFAULT_CONFIG_TEMPLATE);
    }
    println!(
        "Initialized {} (idempotent). Seeded fixture corpus if empty.",
        data_dir().display()
    );
}

/// E04: resolve the strategy actually used for a request. A model
/// request claims one unit of the task's daily budget (default 10);
/// when the budget is exhausted the request falls back to extractive
/// with an honest `fallback` reason instead of failing or fabricating.
fn resolve_strategy(
    entries: &[(String, String)],
    conn: &Connection,
    task: &str,
    now: i64,
) -> (&'static str, Option<&'static str>) {
    if effective_strategy(entries, task) != "model" {
        return ("extractive", None);
    }
    let limit = entries
        .iter()
        .find(|(k, _)| k == &format!("model.{task}.daily_limit"))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(10);
    match claim_budget(conn, task, limit, now) {
        Some(_) => ("model", None),
        None => ("extractive", Some("daily budget exhausted")),
    }
}
/// G8: `config.toml` is re-read at ~19 call sites, some per card or per
/// job. Parsing the same file over and over is pure waste, so the parsed
/// entries are cached keyed by (path, mtime, len); any change to the file
/// invalidates the cache on the next call.
struct CachedConfig {
    path: PathBuf,
    mtime: SystemTime,
    len: u64,
    entries: Vec<(String, String)>,
}

/// Pure cache logic, testable with a counting loader: an unchanged file
/// (same path/mtime/len) is never re-loaded, a changed file is.
fn cached_config_load(
    cache: &mut Option<CachedConfig>,
    path: &Path,
    load: impl FnOnce() -> Vec<(String, String)>,
) -> Vec<(String, String)> {
    let (mtime, len) = match std::fs::metadata(path) {
        Ok(m) => (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()),
        Err(_) => (SystemTime::UNIX_EPOCH, 0),
    };
    if let Some(c) = cache.as_ref()
        && c.path == path
        && c.mtime == mtime
        && c.len == len
    {
        return c.entries.clone();
    }
    let entries = load();
    *cache = Some(CachedConfig {
        path: path.to_path_buf(),
        mtime,
        len,
        entries: entries.clone(),
    });
    entries
}

static CONFIG_CACHE: Mutex<Option<CachedConfig>> = Mutex::new(None);

fn config_entries() -> Vec<(String, String)> {
    let path = data_dir().join("config.toml");
    let mut guard = CONFIG_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cached_config_load(&mut guard, &path, || {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        parse_config(&text).0
    })
}

/// E04: atomically claim one unit of a task's daily model-call budget.
/// The upsert only increments while under the limit, so concurrent
/// claims can never overshoot; returns the new count, or None if full.
fn claim_budget(conn: &Connection, task: &str, limit: i64, now: i64) -> Option<i64> {
    let day = now.div_euclid(86_400);
    let tx = conn.unchecked_transaction().ok()?;
    let changed = tx.execute(
        "INSERT INTO budget_claims(task,day,used) VALUES(?1,?2,1) ON CONFLICT(task,day) DO UPDATE SET used=used+1 WHERE used<?3",
        (task, day, limit),
    ).ok()?;
    if changed == 0 {
        return None;
    }
    let used: i64 = tx
        .query_row(
            "SELECT used FROM budget_claims WHERE task=?1 AND day=?2",
            (task, day),
            |r| r.get(0),
        )
        .ok()?;
    tx.commit().ok()?;
    Some(used)
}

/// E04: read-only peek at a task's remaining daily budget (limit - used,
/// never negative). The enqueue path uses it to avoid queueing jobs that
/// could only fail; unlike `claim_budget` it charges nothing.
fn task_budget_remaining(
    conn: &Connection,
    task: &str,
    entries: &[(String, String)],
    now: i64,
) -> i64 {
    let limit = entries
        .iter()
        .find(|(k, _)| k == &format!("model.{task}.daily_limit"))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(10);
    let day = now.div_euclid(86_400);
    let used: i64 = conn
        .query_row(
            "SELECT used FROM budget_claims WHERE task=?1 AND day=?2",
            params![task, day],
            |r| r.get(0),
        )
        .unwrap_or(0);
    (limit - used).max(0)
}

/// Read-only timing of the feed's hot in-memory functions on the current
/// store. Used by `scripts/perf_scale_check.sh`; prints median milliseconds.
fn cmd_bench(args: &[String]) {
    let n: usize = args
        .first()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10)
        .clamp(1, 100);
    let conn = open_db();
    let median = |mut v: Vec<f64>| -> f64 {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v[v.len() / 2]
    };
    let mut lite = Vec::new();
    let mut unseen = Vec::new();
    let mut page2 = Vec::new();
    for _ in 0..n {
        let t = std::time::Instant::now();
        let rows = load_stories_learned_lite(&conn);
        lite.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(rows.len());
        let t = std::time::Instant::now();
        let rows = unseen_stories(&conn);
        unseen.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(rows.len());
        let t = std::time::Instant::now();
        let ids = active_visit(&conn).map_or_else(Vec::new, |(ids, _)| visit_page_ids(&ids, 2));
        let rows = load_stories_by_ids(&conn, &ids);
        page2.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(rows.len());
    }
    println!("bench ({n} iterations, median ms)");
    println!("  load_stories_learned_lite: {:.2}", median(lite));
    println!("  unseen_stories+dedupe:     {:.2}", median(unseen));
    println!("  visit page-2 load:         {:.2}", median(page2));
}

fn cmd_budget(args: &[String]) {
    let Some(task) = args.first() else {
        eprintln!("usage: rainbow budget <task> <limit>");
        err_exit("missing task");
    };
    let Some(limit) = args.get(1).and_then(|s| s.parse::<i64>().ok()) else {
        eprintln!("usage: rainbow budget <task> <limit>");
        err_exit("missing limit");
    };
    let conn = open_db();
    match claim_budget(&conn, task, limit, now()) {
        Some(used) => println!("budget {task}: claim {used} of {limit}"),
        None => err_exit(&format!("budget {task}: limit {limit} reached")),
    }
}

fn cmd_validate() {
    let path = data_dir().join("config.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let (entries, unknown) = parse_config(&text);
    if text.is_empty() {
        out_line!("ok: no config.toml yet; defaults apply (init writes one).");
        return;
    }
    for (k, v) in &entries {
        out_line!("{k} = {}", redact_secret(k, v));
    }
    for pr in providers_from_config(&entries) {
        out_line!(
            "provider {}: {} ({}, {})",
            pr.task,
            redact_secret("endpoint", &pr.endpoint),
            if is_local_endpoint(&pr.endpoint) {
                "local"
            } else {
                "remote (refused for model output; extractive fallback)"
            },
            pr.policy
        );
    }
    for task in [
        "ask",
        "research",
        "figures",
        "summary",
        "comparison",
        "cluster",
    ] {
        if let Some((v, _)) = prompt_for(task) {
            let model_on =
                strategy_for(&entries, task) == "model" && provider_available(&entries, task);
            out_line!(
                "prompt {task}: {v} (provider {}; strategy {} => {})",
                if provider_available(&entries, task) {
                    "available"
                } else {
                    "unavailable"
                },
                strategy_for(&entries, task),
                if model_on {
                    "model output with extractive fallback"
                } else {
                    "extractive only"
                }
            );
        }
    }
    if !unknown.is_empty() {
        for k in &unknown {
            eprintln!(
                "unknown config key: {k} - remove it or fix the name (known: ui.theme, ui.layout, ingest.max_per_feed, ingest.timeout_secs)"
            );
        }
        std::process::exit(2);
    }
    out_line!(
        "ok: config valid ({} known keys, secrets redacted)",
        entries.len()
    );
}
fn cmd_doctor() {
    let conn = open_db();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| {
            r.get::<usize, i64>(0)
        })
        .unwrap_or(0);
    let s: i64 = conn
        .query_row("SELECT COUNT(*) FROM sources", [], |r| {
            r.get::<usize, i64>(0)
        })
        .unwrap_or(0);
    out_line!(
        "db={} stories={n} sources={s} fts5={}",
        db_path().display(),
        conn.query_row::<String, _, _>("SELECT sqlite_version()", [], |r| r
            .get::<usize, String>(0))
            .unwrap_or_default()
    );
    let ver: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version),0) FROM schema_version",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let ok_sources: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sources WHERE last_status IN ('ok','not-modified')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let err_sources: i64 = conn
        .query_row("SELECT COUNT(*) FROM sources WHERE enabled=1 AND last_checked>0 AND last_status NOT IN ('ok','not-modified')", [], |r| r.get(0))
        .unwrap_or(0);
    let entries = config_entries();
    let (sched_on, iv, rf) = scheduler_config(&entries);
    let (_, unknown) =
        parse_config(&std::fs::read_to_string(data_dir().join("config.toml")).unwrap_or_default());
    let mut model_tasks: Vec<&str> = Vec::new();
    for task in [
        "ask",
        "research",
        "figures",
        "summary",
        "comparison",
        "cluster",
    ] {
        if strategy_for(&entries, task) == "model" && provider_available(&entries, task) {
            model_tasks.push(task);
        }
    }
    out_line!("schema_version={ver}");
    out_line!("sources_healthy={ok_sources}/{s} errors={err_sources}");
    out_line!(
        "scheduler={} interval_secs={iv} visit_refresh_secs={rf}",
        if sched_on { "on" } else { "off" }
    );
    out_line!(
        "model_tasks={}",
        if model_tasks.is_empty() {
            "none (extractive)".to_string()
        } else {
            model_tasks.join(",")
        }
    );
    if !unknown.is_empty() {
        out_line!("config_unknown={}", unknown.join(","));
    }
    let free_mb = available_kb(&data_dir()).map_or(-1, |kb| kb / 1024);
    out_line!("disk_free_mb={free_mb}");
    out_line!("ok: local server needs no credentials; model providers are optional.");
}

/// Health telemetry (owner 2026-12-30): one deterministic detection pass
/// used by both `rainbow health` and the scheduler tick, so regular
/// maintenance and on-demand checks agree. Empty result = healthy.
/// severity is "warn" (worth knowing) or "error" (act on it). Cheap enough
/// to run every tick (a few indexed queries + one df).
#[derive(Clone)]
struct HealthIssue {
    severity: &'static str,
    area: &'static str,
    message: String,
}

fn health_checks(conn: &Connection, now: i64) -> Vec<HealthIssue> {
    let entries = config_entries();
    let (_, interval, _) = scheduler_config(&entries);
    let mut issues = health_source_issues(conn, now, interval);
    issues.extend(health_feed_issues(conn, now));
    issues.extend(health_job_issues(conn, now));
    issues.extend(health_revision_churn_issues(conn, now));
    issues.extend(health_budget_issues(conn, now, &entries));
    issues.extend(health_disk_issues());
    issues.extend(health_backup_issues(now, newest_backup_mtime(&data_dir())));
    issues
}

/// Sources: enabled ones failing, stuck, stale, or never fetched.
fn health_source_issues(conn: &Connection, now: i64, interval: u64) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    let stale_secs: i64 = i64::try_from(interval.max(600) * 6)
        .unwrap_or(i64::MAX)
        .max(3600);
    let Ok(mut st) = conn.prepare(
        "SELECT name, url, last_checked, last_status, fail_count FROM sources WHERE enabled=1",
    ) else {
        return issues;
    };
    let Ok(rows) = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
        ))
    }) else {
        return issues;
    };
    let mut failing: Vec<String> = Vec::new();
    let mut stale: Vec<String> = Vec::new();
    let mut never: Vec<String> = Vec::new();
    for row in rows.filter_map(Result::ok) {
        let (name, url, last_checked, last_status, fail_count) = row;
        // Fixture sources are synthetic and never meant to be fetched, so
        // they are not "stale" or "never fetched" problems.
        if url.contains("fixture.rainbow.local") {
            continue;
        }
        if fail_count >= 3 {
            failing.push(format!("{name} ({fail_count} fails)"));
        } else if last_checked == 0 {
            never.push(name);
        } else if now - last_checked > stale_secs {
            stale.push(name);
        } else if !last_status.is_empty() && last_status != "ok" && last_status != "not-modified" {
            failing.push(format!("{name} ({last_status})"));
        }
    }
    if !failing.is_empty() {
        issues.push(HealthIssue {
            severity: "error",
            area: "sources",
            message: format!("failing sources: {}", failing.join(", ")),
        });
    }
    if !stale.is_empty() {
        issues.push(HealthIssue {
            severity: "warn",
            area: "sources",
            message: format!(
                "stale sources (not fetched in {}h): {}",
                stale_secs / 3600,
                stale.join(", ")
            ),
        });
    }
    if !never.is_empty() {
        issues.push(HealthIssue {
            severity: "warn",
            area: "sources",
            message: format!(
                "{} source(s) never fetched yet: {}",
                never.len(),
                never.join(", ")
            ),
        });
    }
    issues
}

/// Feed freshness: no story in 24h means the pipeline stalled.
fn health_feed_issues(conn: &Connection, now: i64) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    let newest: i64 = conn
        .query_row("SELECT COALESCE(MAX(published),0) FROM stories", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    if newest > 0 && now - newest > 86_400 {
        issues.push(HealthIssue {
            severity: "error",
            area: "feed",
            message: format!(
                "no story in the last 24h (newest {})",
                relative_time(newest, now)
            ),
        });
    }
    issues
}

/// Job queue health: backlog, stuck leases, and a day of failures.
fn health_job_issues(conn: &Connection, now: i64) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    let queued: i64 = conn
        .query_row("SELECT COUNT(*) FROM jobs WHERE status='queued'", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    let stuck: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE status='leased' AND lease_until < ?1",
            [now - 120],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let failed_day: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1",
            [now - 86_400],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if queued > 100 {
        issues.push(HealthIssue {
            severity: "warn",
            area: "jobs",
            message: format!("job backlog: {queued} queued"),
        });
    }
    if stuck > 0 {
        issues.push(HealthIssue {
            severity: "error",
            area: "jobs",
            message: format!("{stuck} lease(s) stuck past expiry"),
        });
    }
    if failed_day > 20 {
        // H8: a bare count told an operator nothing. Break the warning down
        // by kind, name the newest few failures, and count numeric payloads
        // whose story no longer exists (historical noise from pruned
        // stories). The threshold itself is unchanged.
        let cutoff = now - 86_400;
        let mut kind_parts = Vec::new();
        if let Ok(mut st) = conn.prepare(
            "SELECT kind, COUNT(*) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1 GROUP BY kind ORDER BY COUNT(*) DESC, kind",
        ) && let Ok(rows) = st.query_map([cutoff], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        }) {
            for (kind, n) in rows.flatten() {
                kind_parts.push(format!("{kind}={n}"));
            }
        }
        let mut newest = Vec::new();
        if let Ok(mut st) = conn.prepare(
            "SELECT kind, payload, attempts, COALESCE(done_at,created) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1 ORDER BY 4 DESC, id DESC LIMIT 3",
        ) && let Ok(rows) = st.query_map([cutoff], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        }) {
            for (kind, payload, attempts, when) in rows.flatten() {
                let shown: String = payload.chars().take(30).collect();
                let ellipsis = if payload.chars().count() > 30 { "…" } else { "" };
                newest.push(format!(
                    "{kind} {shown}{ellipsis} (x{attempts}, {})",
                    relative_time(when, now)
                ));
            }
        }
        let missing: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1 AND payload GLOB '[0-9]*' AND CAST(payload AS INTEGER) NOT IN (SELECT id FROM stories)",
                [cutoff],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut message = format!(
            "{failed_day} job(s) failed in the last 24h ({})",
            kind_parts.join(", ")
        );
        {
            use std::fmt::Write as _;
            if missing > 0 {
                let _ = write!(message, "; {missing} reference removed stories");
            }
            if !newest.is_empty() {
                let _ = write!(message, "; newest: {}", newest.join("; "));
            }
        }
        issues.push(HealthIssue {
            severity: "warn",
            area: "jobs",
            message,
        });
    }
    issues
}

/// G5: revision-churn signal. A story rewritten many times a day points at
/// an unstable source or a fetch problem; snapshot time is `saved_at` (kept
/// even when G1 stubs older bodies). Warn when any story exceeds 10
/// revisions in 24h and name the top 3 churners so the operator can check
/// the source.
fn health_revision_churn_issues(conn: &Connection, now: i64) -> Vec<HealthIssue> {
    let churn_cutoff = now - 86_400;
    let churny: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM (SELECT story_id FROM story_revisions WHERE saved_at > ?1 GROUP BY story_id HAVING COUNT(*) > 10)",
            [churn_cutoff],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if churny == 0 {
        return Vec::new();
    }
    let mut top = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT r.story_id, COALESCE(s.title, '(removed)'), COUNT(*) FROM story_revisions r LEFT JOIN stories s ON s.id = r.story_id WHERE r.saved_at > ?1 GROUP BY r.story_id HAVING COUNT(*) > 10 ORDER BY COUNT(*) DESC, r.story_id LIMIT 3",
    ) && let Ok(rows) = st.query_map([churn_cutoff], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    }) {
        for (id, title, n) in rows.flatten() {
            let shown: String = title.chars().take(40).collect();
            let ellipsis = if title.chars().count() > 40 { "…" } else { "" };
            top.push(format!("#{id} {shown}{ellipsis} x{n}"));
        }
    }
    let mut message = format!(
        "{churny} stor{} revised >10 times in 24h",
        if churny == 1 { "y" } else { "ies" }
    );
    {
        use std::fmt::Write as _;
        if !top.is_empty() {
            let _ = write!(message, "; top churn: {}", top.join("; "));
        }
    }
    vec![HealthIssue {
        severity: "warn",
        area: "revisions",
        message,
    }]
}

/// Model budgets exhausted today (informational: falls back to extractive).
fn health_budget_issues(
    conn: &Connection,
    now: i64,
    entries: &[(String, String)],
) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    let day = now.div_euclid(86_400);
    for task in ["ask", "research", "summary", "comparison", "cluster"] {
        if strategy_for(entries, task) != "model" {
            continue;
        }
        let limit = entries
            .iter()
            .find(|(k, _)| k == &format!("model.{task}.daily_limit"))
            .and_then(|(_, v)| v.parse::<i64>().ok())
            .filter(|n| *n > 0)
            .unwrap_or(10);
        let used: i64 = conn
            .query_row(
                "SELECT used FROM budget_claims WHERE task=?1 AND day=?2",
                params![task, day],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if used >= limit {
            issues.push(HealthIssue {
                severity: "warn",
                area: "budget",
                message: format!(
                    "{task} daily budget exhausted ({used}/{limit}); using extractive fallback"
                ),
            });
        }
    }
    issues
}

/// Disk headroom (writes stop at the 10 MiB floor; warn well before).
fn health_disk_issues() -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    match available_kb(&data_dir()) {
        None => issues.push(HealthIssue {
            severity: "error",
            area: "disk",
            message: "disk free unknown (df unavailable); writes blocked".to_string(),
        }),
        Some(kb) => {
            if kb < 100 * 1024 {
                issues.push(HealthIssue {
                    severity: "error",
                    area: "disk",
                    message: format!("only {} MiB free on the data volume", kb / 1024),
                });
            } else if kb < 500 * 1024 {
                issues.push(HealthIssue {
                    severity: "warn",
                    area: "disk",
                    message: format!("{} MiB free on the data volume", kb / 1024),
                });
            }
        }
    }
    issues
}

/// G18: file size in bytes for the health lines; None when the file is absent.
fn file_size_bytes(path: &std::path::Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| m.len())
}

/// G18: newest mtime across the scheduled backup files (`backup.sqlite3`
/// and `backups/rainbow-*.sqlite3`) so health can warn on a stale backup.
fn newest_backup_mtime(dir: &std::path::Path) -> Option<std::time::SystemTime> {
    let mut candidates = vec![dir.join("backup.sqlite3")];
    if let Ok(rd) = std::fs::read_dir(dir.join("backups")) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("rainbow-") && name.ends_with(".sqlite3") {
                candidates.push(entry.path());
            }
        }
    }
    let mut newest: Option<std::time::SystemTime> = None;
    for path in candidates {
        let mt = std::fs::metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok());
        let Some(mt) = mt else { continue };
        match newest {
            Some(prev) if prev > mt => {}
            _ => newest = Some(mt),
        }
    }
    newest
}

/// G18: whole days between the newest backup mtime and `now`; None when no
/// backup exists. Pure over the mtime so tests do not need to set file times.
fn backup_age_days(now: i64, mtime: std::time::SystemTime) -> Option<i64> {
    let secs = i64::try_from(mtime.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs()).ok()?;
    Some((now - secs).max(0) / 86_400)
}

/// G18: warn when the newest backup is absent or more than two days old.
fn health_backup_issues(now: i64, mtime: Option<std::time::SystemTime>) -> Vec<HealthIssue> {
    match mtime.and_then(|mt| backup_age_days(now, mt)) {
        None => vec![HealthIssue {
            severity: "warn",
            area: "backup",
            message: "no backup yet (rainbow backup or the scheduled timer)".to_string(),
        }],
        Some(age) if age > 2 => vec![HealthIssue {
            severity: "warn",
            area: "backup",
            message: format!("newest backup is {age}d old (warns after 2)"),
        }],
        _ => vec![],
    }
}

/// G18: cheap reachability line for the model endpoint: one TCP connect
/// with a short timeout to the first configured local provider, no HTTP
/// round trip. Config-only absence reads "not-configured"; a malformed
/// endpoint reads "unknown".
fn model_reachability(entries: &[(String, String)]) -> String {
    let Some(pr) = providers_from_config(entries)
        .into_iter()
        .find(|pr| is_local_endpoint(&pr.endpoint))
    else {
        return "not-configured".to_string();
    };
    let Some((host, port)) = endpoint_host_port(&pr.endpoint) else {
        return "unknown".to_string();
    };
    let reachable = (host.as_str(), port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut addrs| addrs.next())
        .and_then(|addr| {
            std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(500)).ok()
        })
        .is_some();
    if reachable {
        "reachable".to_string()
    } else {
        "unreachable".to_string()
    }
}

fn cmd_health() {
    let conn = open_db();
    let now = now();
    let issues = health_checks(&conn, now);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    let stories = count("SELECT COUNT(*) FROM stories");
    let recent_24h = count(&format!(
        "SELECT COUNT(*) FROM stories WHERE published > {}",
        now - 86_400
    ));
    let recent_7d = count(&format!(
        "SELECT COUNT(*) FROM stories WHERE published > {}",
        now - 7 * 86_400
    ));
    // Fixture sources are synthetic and never fetched, so they are left out
    // of the healthy-source counts to keep the ratio meaningful.
    let enabled_sources = count(
        "SELECT COUNT(*) FROM sources WHERE enabled=1 AND url NOT LIKE '%fixture.rainbow.local%'",
    );
    let healthy_sources = count(
        "SELECT COUNT(*) FROM sources WHERE enabled=1 AND url NOT LIKE '%fixture.rainbow.local%' AND last_status IN ('ok','not-modified')",
    );
    let jobs_queued = count("SELECT COUNT(*) FROM jobs WHERE status='queued'");
    let jobs_leased = count("SELECT COUNT(*) FROM jobs WHERE status='leased'");
    let free_mb = available_kb(&data_dir()).map_or(-1, |kb| kb / 1024);
    let (rev_rows, rev_bytes): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(LENGTH(body)+LENGTH(summary)),0) FROM story_revisions",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0));
    out_line!("rainbow health @ {}", relative_time(now, now));
    out_line!(
        "stories={stories} (24h={recent_24h}, 7d={recent_7d}) sources_healthy={healthy_sources}/{enabled_sources} jobs queued={jobs_queued} leased={jobs_leased} disk_free_mb={free_mb} revisions={rev_rows} rev_body_bytes={rev_bytes}"
    );
    // G18: storage, backup freshness and model reachability lines.
    let db_mb = file_size_bytes(&db_path()).map_or(0, |b| b / 1_048_576);
    let wal_mb =
        file_size_bytes(&db_path().with_extension("sqlite3-wal")).map_or(0, |b| b / 1_048_576);
    let backup_txt = match newest_backup_mtime(&data_dir()).and_then(|mt| backup_age_days(now, mt))
    {
        Some(age) => format!("{age}d ago"),
        None => "never".to_string(),
    };
    let entries = config_entries();
    out_line!(
        "db_mb={db_mb} wal_mb={wal_mb} newest_backup={backup_txt} model_endpoint={}",
        model_reachability(&entries)
    );
    if issues.is_empty() {
        out_line!("issues: none");
        return;
    }
    out_line!("issues ({}):", issues.len());
    for i in &issues {
        out_line!("  [{}] {}: {}", i.severity, i.area, i.message);
    }
    if issues.iter().any(|i| i.severity == "error") {
        std::process::exit(1);
    }
}
struct FetchJob {
    url: String,
    name: String,
    topic: String,
    etag: String,
    last_modified: String,
}
type OutcomeSlot = Option<Result<FetchOutcome, FetchError>>;
type SharedResults = Arc<Mutex<Vec<OutcomeSlot>>>;

/// Explicit `ingest <url>` resolves name/topic from the registered
/// source when the URL matches one, so stories land under the source
/// name and its topic instead of the bare URL and "world" (the
/// scheduler path already does this; the explicit path used to bypass
/// it, which stored Gödel's Lost Letter stories under the feed URL).
/// Unregistered URLs keep the old behaviour.
fn source_identity(conn: &Connection, url: &str) -> (String, String) {
    conn.query_row("SELECT name, topic FROM sources WHERE url=?1", [url], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })
    .unwrap_or_else(|_| (url.to_string(), "world".to_string()))
}

#[allow(clippy::too_many_lines)]
fn cmd_ingest(args: &[String]) -> bool {
    if !disk_writes_ok(&data_dir()) {
        eprintln!("low disk: refusing ingest writes; feed reads unaffected");
        return false;
    }
    let conn = open_db();
    let urls: Vec<String> = args
        .iter()
        .filter(|a| a.starts_with("http"))
        .cloned()
        .collect();
    let mut jobs: Vec<(String, String, String, i64)> = urls
        .into_iter()
        .map(|u| {
            let (name, topic) = source_identity(&conn, &u);
            (u.clone(), name, topic, 0)
        })
        .collect();
    if jobs.is_empty() {
        // Poll configured sources; on empty store, seed fixtures so first launch is readable.
        let rows: Vec<(String, String, String, i64)> =
            match conn.prepare("SELECT url,name,topic,next_retry FROM sources WHERE enabled=1") {
                Ok(mut st) => st
                    .query_map([], |r| {
                        Ok((
                            r.get::<usize, String>(0)?,
                            r.get::<usize, String>(1)?,
                            r.get::<usize, String>(2)?,
                            r.get::<usize, i64>(3).unwrap_or(0),
                        ))
                    })
                    .map_or_default(|it| it.filter_map(Result::ok).collect()),
                Err(_) => Vec::new(),
            };
        jobs = rows;
        if jobs.is_empty() {
            seed(&conn);
            println!("No sources configured; seeded local fixture corpus.");
            return true;
        }
    }
    // T21: bounded parallel fetch (3 workers), sequential single-writer apply.
    let now_ts = now();
    let mut pending: Vec<FetchJob> = Vec::new();
    for (url, name, topic, next_retry) in &jobs {
        if url.contains("fixture.rainbow.local") {
            eprintln!("{url}: fixture source, skipped (no network fetch)");
            continue;
        }
        if args.is_empty() && *next_retry > now_ts {
            println!(
                "{url}: skipped (backoff, retry in {}s)",
                next_retry - now_ts
            );
            continue;
        }
        let (etag, last_modified): (String, String) = conn
            .query_row(
                "SELECT etag, last_modified FROM sources WHERE url=?1",
                params![url],
                |r| Ok((r.get(0).unwrap_or_default(), r.get(1).unwrap_or_default())),
            )
            .unwrap_or_default();
        pending.push(FetchJob {
            url: url.clone(),
            name: name.clone(),
            topic: topic.clone(),
            etag,
            last_modified,
        });
    }
    let pending = Arc::new(pending);
    let results: SharedResults = Arc::new(Mutex::new((0..pending.len()).map(|_| None).collect()));
    let workers = pending.len().clamp(1, 3);
    let mut handles = Vec::new();
    for w in 0..workers {
        let pending = Arc::clone(&pending);
        let results = Arc::clone(&results);
        handles.push(std::thread::spawn(move || {
            let mut i = w;
            while i < pending.len() {
                let job = &pending[i];
                let res =
                    fetch_conditional(&job.url, &job.etag, &job.last_modified, ingest_limits().0);
                if let Ok(mut slots) = results.lock() {
                    slots[i] = Some(res);
                }
                i += workers;
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let (_timeout_secs, max_per_feed) = ingest_limits();
    let (articles_enabled, mut articles_left) = article_fetch_config(&config_entries());
    let mut total = 0;
    let mut outcomes: Vec<OutcomeSlot> = results
        .lock()
        .map_or_default(|mut g| g.iter_mut().map(Option::take).collect());
    for (i, job) in pending.iter().enumerate() {
        let Some(outcome) = outcomes.get_mut(i).and_then(Option::take) else {
            continue;
        };
        let url = &job.url;
        let name = &job.name;
        let topic = &job.topic;
        match outcome {
            Ok(FetchOutcome::Fresh(body, etag, lm)) => {
                record_source_health(&conn, url, "ok", &etag, &lm);
                let mut items = parse_feed(&body, name, topic);
                let parsed = items.len();
                // J2: forum discussion threads are not news items.
                let threads = items
                    .iter()
                    .filter(|it| is_forum_thread(url, &it.title))
                    .count();
                if threads > 0 {
                    items.retain(|it| !is_forum_thread(url, &it.title));
                    eprintln!("{url}: skipped {threads} forum thread item(s)");
                }
                let (items, collapsed, unkeyed) = collapse_feed_items(items);
                if collapsed > 0 || unkeyed > 0 {
                    eprintln!(
                        "{url}: warning: {collapsed} item(s) share a link and {unkeyed} had no link; kept one per link"
                    );
                }
                for it in items.iter().take(max_per_feed) {
                    if insert_story(&conn, it).is_ok() {
                        total += 1;
                        if articles_enabled && articles_left > 0 {
                            let sid: Option<i64> = conn
                                .query_row("SELECT id FROM stories WHERE url=?1", [&it.url], |r| {
                                    r.get(0)
                                })
                                .ok();
                            if let Some(sid) = sid
                                && !has_full_article(&conn, sid)
                            {
                                let _ = maybe_fetch_article(&conn, sid, &it.url);
                                articles_left -= 1;
                            }
                        }
                    }
                }
                println!("{url}: {parsed} stories");
            }
            Ok(FetchOutcome::NotModified) => {
                record_source_health(&conn, url, "not-modified", "", "");
                println!("{url}: not modified (304)");
            }
            Err(e) => {
                record_source_health(&conn, url, &format!("error: {e}"), "", "");
                eprintln!("{url}: skipped ({e})");
            }
        }
    }
    println!("Ingest complete: {total} stored (deduped by URL, revisions bumped).");
    true
}

/// J2 (decision 2026-12-30, eval `docs/eval-community-threads-2026-12-30.md`):
/// discussion threads from forum feeds are not news items. Question-form
/// titles from true forums (Hacker News, Lemmy, Lobsters) are skipped at
/// ingest; news sites are never filtered this way, and Slashdot/Kottke are
/// deliberately outside the forum set because their question headlines can
/// be genuine article titles.
fn is_forum_thread(source_url: &str, title: &str) -> bool {
    let host = source_url
        .split("://")
        .nth(1)
        .unwrap_or("")
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_lowercase();
    if !["news.ycombinator.com", "lemmy.world", "lobste.rs"].contains(&host.as_str()) {
        return false;
    }
    let t = title.trim();
    t.ends_with('?') || t.to_lowercase().starts_with("ask hn:")
}

/// One story per link per feed pass. Items that share a URL would otherwise
/// become "revisions" of one row inside a single ingest (a broken link field
/// once stacked 1,300 unrelated articles on one story), and an item without
/// any http(s) link cannot be keyed at all. Order is kept; the first item
/// for a link wins. Returns the kept items, the number of dropped
/// duplicates and the number of items without a usable link.
fn collapse_feed_items(items: Vec<Story>) -> (Vec<Story>, usize, usize) {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    let (mut collapsed, mut unkeyed) = (0, 0);
    for it in items {
        let key = it.url.trim().to_string();
        if !(key.starts_with("http://") || key.starts_with("https://")) {
            unkeyed += 1;
            continue;
        }
        if seen.insert(key) {
            out.push(it);
        } else {
            collapsed += 1;
        }
    }
    (out, collapsed, unkeyed)
}

fn cmd_add_source(args: &[String]) {
    if args.len() < 2 {
        err_exit("usage: rainbow add-source <name> <url> [topic]");
    }
    let conn = open_db();
    match add_source_row(
        &conn,
        &args[0],
        &args[1],
        args.get(2).map_or("world", String::as_str),
    ) {
        Ok(true) => println!("Added source {}", args[0]),
        Ok(false) => println!("Source already exists: {}", args[0]),
        Err(e) => err_exit(&format!("add-source refused: {e}")),
    }
}

const STARTER_OPML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<opml version="2.0"><head><title>Rainbow starter pack (verified 2026-12-30)</title></head><body>
<outline text="BBC World News" title="BBC World News" type="rss" xmlUrl="https://feeds.bbci.co.uk/news/world/rss.xml" topic="world"/>
<outline text="The Guardian World" title="The Guardian World" type="rss" xmlUrl="https://www.theguardian.com/world/rss" topic="world"/>
<outline text="NPR News" title="NPR News" type="rss" xmlUrl="https://feeds.npr.org/1001/rss.xml" topic="world"/>
<outline text="NYT World" title="NYT World" type="rss" xmlUrl="https://www.nytimes.com/services/xml/rss/nyt/World.xml" topic="world"/>
<outline text="Al Jazeera" title="Al Jazeera" type="rss" xmlUrl="https://www.aljazeera.com/xml/rss/all.xml" topic="world"/>
<outline text="France24" title="France24" type="rss" xmlUrl="https://www.france24.com/en/rss" topic="world"/>
<outline text="MIT Technology Review" title="MIT Technology Review" type="rss" xmlUrl="https://www.technologyreview.com/feed/" topic="ai-tech"/>
<outline text="Wired" title="Wired" type="rss" xmlUrl="https://www.wired.com/feed/rss" topic="ai-tech"/>
<outline text="Hacker News" title="Hacker News" type="rss" xmlUrl="https://news.ycombinator.com/rss" topic="ai-tech"/>
<outline text="Lobsters" title="Lobsters" type="rss" xmlUrl="https://lobste.rs/rss" topic="ai-tech"/>
<outline text="arXiv cs.AI" title="arXiv cs.AI" type="rss" xmlUrl="https://export.arxiv.org/api/query?search_query=cat:%22cs.AI%22&start=0&max_results=20&sortBy=submittedDate&sortOrder=descending" topic="ai-tech"/>
<outline text="Ars Technica" title="Ars Technica" type="rss" xmlUrl="https://feeds.arstechnica.com/arstechnica/index" topic="ai-tech"/>
<outline text="The Verge" title="The Verge" type="rss" xmlUrl="https://www.theverge.com/rss/index.xml" topic="ai-tech"/>
<outline text="Quanta Magazine" title="Quanta Magazine" type="rss" xmlUrl="https://www.quantamagazine.org/feed/" topic="science"/>
<outline text="ScienceDaily" title="ScienceDaily" type="rss" xmlUrl="https://www.sciencedaily.com/rss/top.xml" topic="science"/>
<outline text="Phys.org" title="Phys.org" type="rss" xmlUrl="https://phys.org/rss-feed/" topic="science"/>
<outline text="New Scientist" title="New Scientist" type="rss" xmlUrl="https://www.newscientist.com/feed/" topic="science"/>
<outline text="PBS NewsHour" title="PBS NewsHour" type="rss" xmlUrl="https://www.pbs.org/newshour/feeds/rss/headlines" topic="us"/>
<outline text="Politico" title="Politico" type="rss" xmlUrl="https://rss.politico.com/politics-news.xml" topic="us"/>
<outline text="NBC News" title="NBC News" type="rss" xmlUrl="https://feeds.nbcnews.com/nbcnews/public/news" topic="us"/>
<outline text="CBS News" title="CBS News" type="rss" xmlUrl="https://www.cbsnews.com/latest/rss/main" topic="us"/>
<outline text="Chalkbeat" title="Chalkbeat" type="rss" xmlUrl="https://www.chalkbeat.org/arc/outboundfeeds/rss/?outputType=xml" topic="education"/>
<outline text="Inside Higher Ed" title="Inside Higher Ed" type="rss" xmlUrl="https://www.insidehighered.com/rss.xml" topic="education"/>
<outline text="The Hechinger Report" title="The Hechinger Report" type="rss" xmlUrl="https://hechingerreport.org/feed/" topic="education"/>
<outline text="BBC Education" title="BBC Education" type="rss" xmlUrl="https://feeds.bbci.co.uk/news/education/rss.xml" topic="education"/>
<outline text="Terence Tao" title="Terence Tao" type="rss" xmlUrl="https://terrytao.wordpress.com/feed/" topic="math"/>
<outline text="arXiv math.HO" title="arXiv math.HO" type="atom" xmlUrl="https://export.arxiv.org/api/query?search_query=cat:%22math.HO%22&start=0&max_results=15&sortBy=submittedDate&sortOrder=descending" topic="math"/>
<outline text="NASA" title="NASA" type="rss" xmlUrl="https://www.nasa.gov/feed/" topic="astronomy"/>
<outline text="Sky &amp; Telescope" title="Sky &amp; Telescope" type="rss" xmlUrl="https://skyandtelescope.org/astronomy-news/feed/" topic="astronomy"/>
<outline text="EarthSky" title="EarthSky" type="rss" xmlUrl="https://earthsky.org/feed/" topic="astronomy"/>
<outline text="Boing Boing" title="Boing Boing" type="rss" xmlUrl="https://boingboing.net/feed/" topic="culture"/>
<outline text="Longreads" title="Longreads" type="rss" xmlUrl="https://longreads.com/feed/" topic="culture"/>
<outline text="Aeon" title="Aeon" type="rss" xmlUrl="https://aeon.co/feed" topic="culture"/>
<outline text="Colossal" title="Colossal" type="rss" xmlUrl="https://www.thisiscolossal.com/feed/" topic="culture"/>
<outline text="Lemmy.world" title="Lemmy.world" type="rss" xmlUrl="https://lemmy.world/feeds/all.xml" topic="community"/>
<outline text="Slashdot" title="Slashdot" type="rss" xmlUrl="https://news.slashdot.org/rss/slashdot.rss" topic="community"/>
<outline text="Kottke" title="Kottke" type="rss" xmlUrl="https://feeds.feedburner.com/kottke" topic="community"/>
<outline text="London Math Society" title="London Math Society" type="rss" xmlUrl="https://www.lms.ac.uk/rss.xml" topic="math"/>
<outline text="Gödel's Lost Letter" title="Gödel's Lost Letter" type="rss" xmlUrl="https://rjlipton.wordpress.com/feed/" topic="math"/>
<outline text="STAT News" title="STAT News" type="rss" xmlUrl="https://www.statnews.com/feed/" topic="health"/>
<outline text="MedPage Today" title="MedPage Today" type="rss" xmlUrl="https://www.medpagetoday.com/rss/headlines.xml" topic="health"/>
<outline text="EdSource" title="EdSource" type="rss" xmlUrl="https://edsource.org/feed" topic="education"/>
<outline text="BBC Sport" title="BBC Sport" type="rss" xmlUrl="https://feeds.bbci.co.uk/sport/rss.xml" topic="sports"/>
<outline text="Universe Today" title="Universe Today" type="rss" xmlUrl="https://www.universetoday.com/feed/" topic="astronomy"/>
<outline text="Healthcare Dive" title="Healthcare Dive" type="rss" xmlUrl="https://www.healthcaredive.com/feeds/news/" topic="health"/>
<outline text="BBC Health" title="BBC Health" type="rss" xmlUrl="https://feeds.bbci.co.uk/news/health/rss.xml" topic="health"/>
<outline text="KFF Health News" title="KFF Health News" type="rss" xmlUrl="https://kffhealthnews.org/feed/" topic="health"/>
<outline text="Math with Bad Drawings" title="Math with Bad Drawings" type="rss" xmlUrl="https://mathwithbaddrawings.com/feed/" topic="math"/>
<outline text="Guardian Science" title="Guardian Science" type="rss" xmlUrl="https://www.theguardian.com/science/rss" topic="science"/>
<outline text="The Marginalian" title="The Marginalian" type="rss" xmlUrl="https://www.themarginalian.org/feed/" topic="culture"/>
<outline text="Literary Hub" title="Literary Hub" type="rss" xmlUrl="https://lithub.com/feed/" topic="culture"/>
</body></opml>"#;

fn opml_attr(tag: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    // Export escapes attribute values with esc(); undo it so an
    // export -> import roundtrip preserves names and URLs exactly.
    Some(
        tag[start..end]
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}
fn parse_opml(xml: &str) -> Vec<(String, String, String)> {
    let mut out = vec![];
    for seg in xml.split("<outline").skip(1) {
        let Some(end) = seg.find('>') else { continue };
        let tag = &seg[..end];
        let Some(url) = opml_attr(tag, "xmlUrl") else {
            continue;
        };
        let name = opml_attr(tag, "text")
            .or_else(|| opml_attr(tag, "title"))
            .unwrap_or_else(|| url.clone());
        let topic = opml_attr(tag, "topic").unwrap_or_else(|| "world".into());
        out.push((name, url, topic));
    }
    out
}
/// Describe what a pack covers so the owner can see variety at a glance:
/// one line per topic with its source count.
fn describe_pack(xml: &str) {
    let mut topics: Vec<(String, usize)> = Vec::new();
    for (_, _, topic) in parse_opml(xml) {
        if let Some(slot) = topics.iter_mut().find(|(t, _)| *t == topic) {
            slot.1 += 1;
        } else {
            topics.push((topic, 1));
        }
    }
    topics.sort();
    for (topic, n) in topics {
        println!("  {topic}: {n} source(s)");
    }
}

/// G12: source input caps. Names and topics are labels, URLs are feed
/// addresses; all stay small on purpose. One import is capped so a single
/// oversized or hostile file cannot flood the store or the fetch queue.
const MAX_SOURCE_NAME: usize = 120;
const MAX_SOURCE_TOPIC: usize = 60;
const MAX_SOURCE_URL: usize = 2048;
const MAX_IMPORT_SOURCES: usize = 500;

/// Validate one source's fields, returning Err(reason) on the first
/// problem. An empty topic is allowed (callers default it to "world").
fn validate_source_fields(name: &str, url: &str, topic: &str) -> Result<(), String> {
    let name = name.trim();
    let url = url.trim();
    let topic = topic.trim();
    if name.is_empty() || url.is_empty() {
        return Err("name and url are required".into());
    }
    if name.chars().count() > MAX_SOURCE_NAME {
        return Err(format!("name longer than {MAX_SOURCE_NAME} characters"));
    }
    if !topic.is_empty() && topic.chars().count() > MAX_SOURCE_TOPIC {
        return Err(format!("topic longer than {MAX_SOURCE_TOPIC} characters"));
    }
    if url.chars().count() > MAX_SOURCE_URL {
        return Err(format!("url longer than {MAX_SOURCE_URL} characters"));
    }
    check_url(url)?;
    Ok(())
}

/// G12: result of an OPML import/install: how many sources were inserted,
/// why the rest were rejected, and whether the per-import cap stopped it.
struct OpmlImport {
    inserted: usize,
    rejected: Vec<String>,
    capped: bool,
}

fn install_opml(conn: &Connection, xml: &str) -> OpmlImport {
    let mut inserted = 0;
    let mut rejected = Vec::new();
    let mut capped = false;
    for (processed, (name, url, topic)) in parse_opml(xml).into_iter().enumerate() {
        if processed >= MAX_IMPORT_SOURCES {
            capped = true;
            break;
        }
        // G12: validate every outline (URL guard + field caps) and count
        // the rejects instead of importing blindly.
        if let Err(reason) = validate_source_fields(&name, &url, &topic) {
            rejected.push(format!("{}: {reason}", name.trim()));
            continue;
        }
        let name = name.trim();
        let url = url.trim();
        let topic = topic.trim();
        let topic = if topic.is_empty() { "world" } else { topic };
        if conn
            .execute(
                "INSERT OR IGNORE INTO sources(name,url,topic) VALUES(?1,?2,?3)",
                params![name, url, topic],
            )
            .unwrap_or(0)
            > 0
        {
            inserted += 1;
        }
    }
    OpmlImport {
        inserted,
        rejected,
        capped,
    }
}

/// G12: tell the operator what an import skipped, so a bad outline is not
/// silently dropped.
fn report_import_rejects(res: &OpmlImport) {
    if !res.rejected.is_empty() {
        println!(
            "  skipped {} source(s): {}",
            res.rejected.len(),
            res.rejected.join("; ")
        );
    }
    if res.capped {
        println!("  import capped at {MAX_IMPORT_SOURCES} sources; re-run to import the rest.");
    }
}
#[allow(
    clippy::collapsible_if,
    clippy::format_push_string,
    clippy::many_single_char_names
)]
/// T09: one OPML export used by CLI and the Sources page.
fn opml_export(conn: &Connection) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\"><head><title>Rainbow sources</title></head><body>\n",
    );
    if let Ok(mut st) = conn.prepare("SELECT name,url,topic FROM sources ORDER BY name")
        && let Ok(rows) = st.query_map([], |r| {
            Ok((
                r.get::<usize, String>(0)?,
                r.get::<usize, String>(1)?,
                r.get::<usize, String>(2)?,
            ))
        })
    {
        for r in rows.flatten() {
            out.push_str(&format!(
                "<outline text=\"{}\" title=\"{}\" type=\"rss\" xmlUrl=\"{}\" topic=\"{}\"/>\n",
                esc(&r.0),
                esc(&r.0),
                esc(&r.1),
                esc(&r.2)
            ));
        }
    }
    out.push_str("</body></opml>\n");
    out
}

fn add_source_row(conn: &Connection, name: &str, url: &str, topic: &str) -> Result<bool, String> {
    // G12: same caps and URL guard as the OPML import path.
    validate_source_fields(name, url, topic)?;
    let name = name.trim();
    let url = url.trim();
    let topic = topic.trim();
    let topic = if topic.is_empty() { "world" } else { topic };
    let n = conn
        .execute(
            "INSERT OR IGNORE INTO sources(name,url,topic) VALUES(?1,?2,?3)",
            params![name, url, topic],
        )
        .map_err(|e| e.to_string())?;
    Ok(n > 0)
}
fn toggle_source(conn: &Connection, id: i64, enabled: Option<bool>) -> bool {
    let current: Option<i64> = conn
        .query_row("SELECT enabled FROM sources WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .ok();
    let Some(current) = current else {
        return false;
    };
    let next = enabled.map_or_else(|| i64::from(current == 0), i64::from);
    conn.execute(
        "UPDATE sources SET enabled=?1 WHERE id=?2",
        params![next, id],
    )
    .is_ok()
}
fn delete_source(conn: &Connection, id: i64) -> bool {
    conn.execute("DELETE FROM sources WHERE id=?1", [id])
        .is_ok_and(|n| n > 0)
}
fn remove_preference(conn: &Connection, topic: &str) {
    let prev: String = conn
        .query_row(
            "SELECT weight FROM preferences WHERE topic=?1",
            [topic],
            |r| r.get::<_, i64>(0),
        )
        .ok()
        .map_or_default(|w| w.to_string());
    let _ = conn.execute("DELETE FROM preferences WHERE topic=?1", [topic]);
    let version: i64 = conn
        .query_row("SELECT COALESCE(MAX(version),0)+1 FROM diary", [], |r| {
            r.get(0)
        })
        .unwrap_or(1);
    let _ = conn.execute(
        "INSERT INTO diary(version,kind,topic,prev,new,text,created) VALUES(?1,'preference',?2,?3,'',?4,?5)",
        params![
            version,
            topic,
            prev,
            format!("Preference removed: {topic}"),
            now()
        ],
    );
}

fn sources_html(conn: &Connection) -> String {
    let now_ts = now();
    let rows: Vec<String> = match conn.prepare(
        "SELECT id,name,url,topic,enabled,last_status,last_checked FROM sources ORDER BY enabled DESC, name",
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
                let state = if enabled == 0 {
                    "disabled".to_string()
                } else if status == "ok" {
                    "ok".to_string()
                } else if status == "not-modified" {
                    "not modified".to_string()
                } else if status.is_empty() || status == "0" {
                    "not checked yet".to_string()
                } else {
                    status.clone()
                };
                let when = if checked > 0 {
                    relative_time(checked, now_ts)
                } else {
                    String::new()
                };
                Ok(format!(
                    "<li class=\"src-row\"><div class=\"src-main\"><strong>{name}</strong><span class=\"src-url\">{url}</span></div><div class=\"src-meta\"><span class=\"tag\">{topic}</span><span class=\"health{ok}\" title=\"Last check\">{state}{when_part}</span><button class=\"ghost\" data-action=\"toggle-source\" data-id=\"{id}\">{toggle}</button><button class=\"ghost danger\" data-action=\"delete-source\" data-id=\"{id}\">Remove</button></div></li>",
                    name = esc(&name),
                    url = esc(&url),
                    topic = esc(&topic),
                    ok = if state == "ok" || state == "not modified" { " ok" } else { " warn" },
                    state = esc(&state),
                    when_part = if when.is_empty() { String::new() } else { format!(" · {when}") },
                    id = id,
                    toggle = if enabled == 0 { "Enable" } else { "Disable" },
                ))
            })
            .map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    let count = rows.len();
    format!(
        "<div class=\"page-head\"><h1 class=\"page-title\">Sources</h1><p>{count} configured</p></div><div class=\"panel panel-flush\"><h2>Add a source</h2><form class=\"inline-form\" data-action=\"add-source\"><input id=\"src-name\" placeholder=\"Name\" aria-label=\"Source name\" required><input id=\"src-url\" placeholder=\"https://example.com/feed.xml\" aria-label=\"Feed URL\" required><input id=\"src-topic\" placeholder=\"Topic (world)\" aria-label=\"Topic\"><button>Add source</button></form><p class=\"note\">Feeds are checked before saving: only public http(s) URLs are accepted.</p></div><ul class=\"sources-list\">{rows}</ul><div class=\"pager\"><a class=\"btn\" href=\"/sources/export\">Export OPML</a><label class=\"btn\">Import OPML<input type=\"file\" id=\"opml-file\" accept=\".opml,.xml,text/xml\" hidden data-action=\"import-opml\"></label></div>",
        rows = if rows.is_empty() {
            "<li class=\"empty\">No sources yet. Add one above or import an OPML file.</li>"
                .to_string()
        } else {
            rows.join("")
        }
    )
}

fn preferences_html(conn: &Connection) -> String {
    let rows: Vec<String> = match conn
        .prepare("SELECT topic,weight FROM preferences ORDER BY topic")
    {
        Ok(mut st) => st
            .query_map([], |r| {
                let topic: String = r.get(0)?;
                let weight: i64 = r.get(1)?;
                Ok(format!(
                    "<li class=\"src-row\"><div class=\"src-main\"><strong>{topic}</strong><span class=\"src-url\">weight {weight} (range -5 to 5)</span></div><div class=\"src-meta\"><button class=\"ghost\" data-action=\"remove-preference\" data-topic=\"{topic_js}\">Remove</button></div></li>",
                    topic = esc(&topic),
                    topic_js = esc_js(&topic),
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
        "<div class=\"page-head\"><h1 class=\"page-title\">Preferences</h1><p>Explicit topic weights dominate learned nudges</p></div><div class=\"panel panel-flush\"><h2>Set a topic weight</h2><form class=\"inline-form\" data-action=\"add-preference\"><input id=\"pref-topic\" placeholder=\"Topic (e.g. world)\" aria-label=\"Topic\" required><select id=\"pref-weight\" aria-label=\"Weight\">{options}</select><button>Save weight</button></form><p class=\"note\">Every change and removal is recorded on <a href=\"/what-changed\">What changed</a>. Learned nudges from feedback can be reset without losing explicit weights: <button class=\"ghost\" data-action=\"reset-learning\">Reset learned state</button></p></div><ul class=\"sources-list\">{rows}</ul>{worth}",
        rows = if rows.is_empty() {
            "<li class=\"empty\">No explicit preferences yet.</li>".to_string()
        } else {
            rows.join("")
        },
        worth = worth_it_html(conn, now())
    )
}

fn settings_html() -> String {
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

fn cmd_sources(args: &[String]) {
    let conn = open_db();
    match args.first().map(String::as_str) {
        Some("install") => {
            let xml = args
                .get(1)
                .and_then(|p| std::fs::read_to_string(p).ok())
                .unwrap_or_else(|| STARTER_OPML.to_string());
            let res = install_opml(&conn, &xml);
            println!(
                "Installed {} new source(s) from starter pack.",
                res.inserted
            );
            report_import_rejects(&res);
            describe_pack(&xml);
        }
        Some("list") => {
            if let Ok(mut st) =
                conn.prepare("SELECT name,url,topic,enabled FROM sources ORDER BY name")
                && let Ok(rows) = st.query_map([], |r| {
                    Ok((
                        r.get::<usize, String>(0)?,
                        r.get::<usize, String>(1)?,
                        r.get::<usize, String>(2)?,
                        r.get::<usize, i64>(3)?,
                    ))
                })
            {
                for r in rows.flatten() {
                    println!("{} | {} | {} | enabled={}", r.0, r.1, r.2, r.3);
                }
            }
        }
        Some("export") => {
            println!("{}", opml_export(&conn));
        }
        Some("import") => {
            let Some(path) = args.get(1) else {
                err_exit("usage: rainbow sources import <opml-file>")
            };
            let xml = std::fs::read_to_string(path)
                .unwrap_or_else(|e| err_exit(&format!("read {path}: {e}")));
            let res = install_opml(&conn, &xml);
            println!("Imported {} new source(s) from {path}.", res.inserted);
            report_import_rejects(&res);
            describe_pack(&xml);
        }
        _ => err_exit("usage: rainbow sources install|list|export|import <file>"),
    }
}

/// W04: fail closed. A file is only a valid backup if SQLite integrity
/// passes and the Rainbow tables exist. Garbage or partial files are rejected.
fn verify_db(path: &str) -> Result<(), String> {
    let conn = Connection::open(path).map_err(|e| format!("open {path}: {e}"))?;
    let ok: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get::<usize, String>(0))
        .map_err(|e| format!("integrity_check: {e}"))?;
    if ok != "ok" {
        return Err(format!("integrity_check failed: {ok}"));
    }
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table'")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<usize, String>(0))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    for required in ["stories", "sources"] {
        if !tables.iter().any(|x| x == required) {
            return Err(format!("missing table: {required}"));
        }
    }
    Ok(())
}

/// G18: cheap fail-closed integrity gate (`quick_check` is the fast variant
/// of `integrity_check`). Used to prove a live DB is worth backing up before
/// the drill copies it.
fn quick_check_db(conn: &Connection) -> Result<(), String> {
    let ok: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get::<usize, String>(0))
        .map_err(|e| format!("quick_check: {e}"))?;
    if ok != "ok" {
        return Err(format!("quick_check failed: {ok}"));
    }
    Ok(())
}

// Backup/restore copy in modest chunks and yield briefly between them so
// the source keeps serving. The earlier 10 s pause between 100-page chunks
// made a 12 MB backup (2942 pages) take ~5 minutes of pure sleeping; WAL
// lets the source keep working during a copy, so a 1 ms yield is plenty and
// a backup finishes in well under a second.
const BACKUP_CHUNK_PAGES: i32 = 100;
const BACKUP_CHUNK_PAUSE: std::time::Duration = std::time::Duration::from_millis(1);

fn backup_assets_dir(db_path: &str) -> PathBuf {
    Path::new(db_path).with_extension("assets")
}

fn backup_asset_paths(conn: &Connection) -> Result<Vec<String>, String> {
    let mut st = conn
        .prepare("SELECT path FROM assets ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

/// Verify that a database snapshot plus its sidecar asset directory are
/// complete. Returns the referenced asset paths; fails closed on a missing or
/// unsafe file.
fn verify_backup_assets(db_path: &str) -> Result<Vec<String>, String> {
    let conn = Connection::open(db_path).map_err(|e| format!("open {db_path}: {e}"))?;
    let paths = backup_asset_paths(&conn).unwrap_or_default();
    let side = backup_assets_dir(db_path);
    for rel in &paths {
        if !safe_asset_rel(rel) {
            return Err(format!("unsafe asset path in backup: {rel}"));
        }
        if !side.join(rel).is_file() {
            return Err(format!("backup missing asset file: {rel}"));
        }
    }
    Ok(paths)
}

fn cmd_backup(args: &[String]) {
    let dest = args.first().cloned().unwrap_or_else(|| {
        data_dir()
            .join("backup.sqlite3")
            .to_string_lossy()
            .into_owned()
    });
    // Write to a temp file and only publish it once verified, so a partial
    // or corrupt backup is never advertised as good.
    let tmp = format!("{dest}.tmp");
    let _ = std::fs::remove_file(&tmp);
    let conn = open_db();
    let mut dest_conn = Connection::open(&tmp).unwrap_or_else(|e| err_exit(&format!("{e}")));
    let result = rusqlite::backup::Backup::new(&conn, &mut dest_conn)
        .map_err(|e| e.to_string())
        .and_then(|b| {
            b.run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
                .map_err(|e| e.to_string())
        });
    drop(dest_conn);
    if let Err(e) = result.and_then(|()| verify_db(&tmp)) {
        let _ = std::fs::remove_file(&tmp);
        err_exit(&format!("backup failed, nothing published: {e}"));
    }
    // Snapshot referenced re-encoded assets next to the DB, staging them
    // before publishing so a missing file can never produce a half backup.
    let asset_paths =
        backup_asset_paths(&conn).unwrap_or_else(|e| err_exit(&format!("backup assets: {e}")));
    let side = backup_assets_dir(&dest);
    let tmp_side = PathBuf::from(format!("{}.tmp", side.display()));
    let _ = std::fs::remove_dir_all(&tmp_side);
    if let Err(e) = std::fs::create_dir_all(&tmp_side) {
        let _ = std::fs::remove_file(&tmp);
        err_exit(&format!("backup assets dir: {e}"));
    }
    for rel in &asset_paths {
        if !safe_asset_rel(rel) {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_dir_all(&tmp_side);
            err_exit(&format!("backup failed: unsafe asset path {rel}"));
        }
        let from = data_dir().join("assets").join(rel);
        let to = tmp_side.join(rel);
        let copied = std::fs::read(&from).and_then(|bytes| {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&to, bytes)
        });
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_dir_all(&tmp_side);
            err_exit(&format!("backup failed: referenced asset {rel}: {e}"));
        }
    }
    if side.exists() {
        let _ = std::fs::remove_dir_all(&side);
    }
    std::fs::rename(&tmp_side, &side).unwrap_or_else(|e| {
        let _ = std::fs::remove_file(&tmp);
        err_exit(&format!("backup assets publish: {e}"))
    });
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_dir_all(&side);
        err_exit(&format!("backup publish: {e}"));
    }
    println!(
        "Backed up to {dest} (verified, {} asset(s))",
        asset_paths.len()
    );
}
fn cmd_restore(args: &[String]) {
    let Some(src) = args.first() else {
        err_exit("usage: rainbow restore <backup-file>")
    };
    // Fail closed: validate the archive (and its asset sidecar) before
    // touching the live DB.
    verify_db(src).unwrap_or_else(|e| err_exit(&format!("restore refused, corrupt backup: {e}")));
    let asset_paths = verify_backup_assets(src)
        .unwrap_or_else(|e| err_exit(&format!("restore refused, incomplete backup: {e}")));
    let live = db_path();
    if live.exists() {
        let keep = live.with_extension("sqlite3.pre-restore");
        // Online backup API, not a raw file copy: committed WAL frames belong
        // in the safety snapshot too.
        let live_conn = Connection::open(&live)
            .unwrap_or_else(|e| err_exit(&format!("open live db for pre-restore: {e}")));
        let tmp = keep.with_extension("tmp");
        let _ = std::fs::remove_file(&tmp);
        let mut dest = Connection::open(&tmp)
            .unwrap_or_else(|e| err_exit(&format!("open pre-restore copy: {e}")));
        let copied = rusqlite::backup::Backup::new(&live_conn, &mut dest)
            .map_err(|e| e.to_string())
            .and_then(|b| {
                b.run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
                    .map_err(|e| e.to_string())
            });
        drop(dest);
        match copied {
            Ok(()) => std::fs::rename(&tmp, &keep)
                .unwrap_or_else(|e| err_exit(&format!("pre-restore publish: {e}"))),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                err_exit(&format!("pre-restore backup: {e}"));
            }
        }
    }
    let src_conn = Connection::open(src).unwrap_or_else(|e| err_exit(&format!("{e}")));
    let mut dest = open_db();
    rusqlite::backup::Backup::new(&src_conn, &mut dest)
        .map_err(|e| e.to_string())
        .and_then(|b| {
            b.run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
                .map_err(|e| e.to_string())
        })
        .unwrap_or_else(|e| err_exit(&format!("restore: {e}")));
    if !asset_paths.is_empty() {
        let side = backup_assets_dir(src);
        let dest_assets = data_dir().join("assets");
        std::fs::create_dir_all(&dest_assets)
            .unwrap_or_else(|e| err_exit(&format!("restore assets dir: {e}")));
        for rel in &asset_paths {
            let from = side.join(rel);
            let to = dest_assets.join(rel);
            if let Some(parent) = to.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::copy(&from, &to)
                .unwrap_or_else(|e| err_exit(&format!("restore asset {rel}: {e}")));
        }
    }
    println!(
        "Restored from {src} (current DB kept as .pre-restore, {} asset(s))",
        asset_paths.len()
    );
}
/// L04 backup drill: back up the live DB to a scratch file, verify
/// it, restore it into a second scratch DB and confirm the story
/// count survives. Returns the restored story count.
fn run_drill(conn: &Connection) -> Result<i64, String> {
    // G18: prove the source passes a cheap integrity gate before a
    // drill backs it up; the scheduled drill path runs this daily.
    quick_check_db(conn)?;
    let dir = std::env::temp_dir().join(format!("rb-drill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let backup = dir.join("drill-backup.sqlite3");
    let mut dest_conn = Connection::open(&backup).map_err(|e| e.to_string())?;
    rusqlite::backup::Backup::new(conn, &mut dest_conn)
        .map_err(|e| e.to_string())?
        .run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
        .map_err(|e| e.to_string())?;
    drop(dest_conn);
    verify_db(&backup.to_string_lossy())?;
    let restored = dir.join("drill-restored.sqlite3");
    let src = Connection::open(&backup).map_err(|e| e.to_string())?;
    let mut dest = Connection::open(&restored).map_err(|e| e.to_string())?;
    rusqlite::backup::Backup::new(&src, &mut dest)
        .map_err(|e| e.to_string())?
        .run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
        .map_err(|e| e.to_string())?;
    drop(dest);
    verify_db(&restored.to_string_lossy())?;
    let check = Connection::open(&restored).map_err(|e| e.to_string())?;
    let count: i64 = check
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(count)
}

fn run_drill_archive(path: &str) -> Result<(i64, usize), String> {
    verify_db(path)?;
    let asset_paths = verify_backup_assets(path)?;
    let dir = std::env::temp_dir().join(format!("rb-drill-archive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let restored = dir.join("restored.sqlite3");
    let src = Connection::open(path).map_err(|e| e.to_string())?;
    let mut dest = Connection::open(&restored).map_err(|e| e.to_string())?;
    rusqlite::backup::Backup::new(&src, &mut dest)
        .map_err(|e| e.to_string())?
        .run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
        .map_err(|e| e.to_string())?;
    drop(dest);
    verify_db(&restored.to_string_lossy())?;
    let src_count: i64 = src
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let check = Connection::open(&restored).map_err(|e| e.to_string())?;
    let count: i64 = check
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    if count != src_count {
        return Err(format!(
            "restored story count {count} differs from source {src_count}"
        ));
    }
    Ok((count, asset_paths.len()))
}

fn cmd_drill(args: &[String]) {
    if let Some(path) = args.first() {
        match run_drill_archive(path) {
            Ok((count, assets)) => println!(
                "drill ok: archive verified, restore kept {count} stories and {assets} assets"
            ),
            Err(e) => err_exit(&format!("drill failed: {e}")),
        }
        return;
    }
    let conn = open_db();
    match run_drill(&conn) {
        Ok(count) => println!("drill ok: backup verified, restore round-trip kept {count} stories"),
        Err(e) => err_exit(&format!("drill failed: {e}")),
    }
}

fn cmd_ask(args: &[String]) {
    let conn = open_db();
    let ans = ask(&conn, &args.join(" "));
    println!("{}", serde_json::to_string_pretty(&ans).unwrap_or_default());
}

/// M01: recorded eval runner. Suites pin case IDs, split, role,
/// license and prompt/schema/scorer versions. Recorded responders
/// are deterministic (no network), and timing goes to a separate
/// file so report.json diffs are byte-stable between runs.
fn validate_suite(suite: &Value) -> Result<(), String> {
    let cases = suite
        .get("cases")
        .and_then(Value::as_array)
        .ok_or("suite: missing cases array")?;
    if cases.is_empty() {
        return Err("suite: no cases".into());
    }
    for key in ["prompt_version", "schema_version", "scorer_version"] {
        if suite.get(key).and_then(Value::as_str).is_none() {
            return Err(format!("suite: missing {key}"));
        }
    }
    let mut ids = std::collections::HashSet::new();
    for c in cases {
        let id = c
            .get("id")
            .and_then(Value::as_str)
            .ok_or("case: missing id")?;
        if !ids.insert(id) {
            return Err(format!("suite: duplicate case id {id}"));
        }
        match c.get("split").and_then(Value::as_str) {
            Some("dev" | "heldout") => {}
            _ => return Err(format!("case {id}: split must be dev or heldout")),
        }
        if c.get("license")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return Err(format!("case {id}: missing license"));
        }
        if c.get("role").and_then(Value::as_str).is_none() {
            return Err(format!("case {id}: missing role"));
        }
    }
    Ok(())
}

fn cmd_eval_compare(args: &[String]) {
    let mut baseline_dir = String::new();
    let mut candidate_dir = String::new();
    let mut out_dir = String::new();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let Some(v) = it.next() else {
            eprintln!("missing value for {flag}");
            std::process::exit(2);
        };
        match flag.as_str() {
            "--baseline" => baseline_dir.clone_from(v),
            "--candidate" => candidate_dir.clone_from(v),
            "--out" => out_dir.clone_from(v),
            _ => {
                eprintln!("unknown flag {flag}");
                std::process::exit(2);
            }
        }
    }
    let load = |dir: &str, label: &str| -> Value {
        serde_json::from_str(
            &std::fs::read_to_string(Path::new(dir).join("report.json"))
                .unwrap_or_else(|e| err_exit(&format!("{label} report: {e}"))),
        )
        .unwrap_or_else(|e| err_exit(&format!("{label} report parse: {e}")))
    };
    let comparison = compare_reports(
        &load(&baseline_dir, "baseline"),
        &load(&candidate_dir, "candidate"),
    );
    std::fs::create_dir_all(&out_dir).unwrap_or_else(|e| err_exit(&format!("out dir: {e}")));
    std::fs::write(
        Path::new(&out_dir).join("comparison.json"),
        serde_json::to_string_pretty(&comparison).unwrap_or_default(),
    )
    .unwrap_or_else(|e| err_exit(&format!("write comparison: {e}")));
    let mut md = String::from("# Eval comparison\n\n");
    if let Some(verdicts) = comparison.get("verdicts").and_then(Value::as_array) {
        for v in verdicts {
            {
                use std::fmt::Write as _;
                let _ = writeln!(
                    md,
                    "- {}: {} (paired {}, heldout {}, baseline {}/candidate {})",
                    v.get("role").and_then(Value::as_str).unwrap_or(""),
                    v.get("verdict").and_then(Value::as_str).unwrap_or(""),
                    v.get("paired").and_then(Value::as_u64).unwrap_or(0),
                    v.get("heldout").and_then(Value::as_u64).unwrap_or(0),
                    v.get("baseline_all_ok")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    v.get("candidate_all_ok")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                );
            }
        }
    }
    std::fs::write(Path::new(&out_dir).join("comparison.md"), md)
        .unwrap_or_else(|e| err_exit(&format!("write comparison.md: {e}")));
    println!("comparison written to {out_dir}/comparison.json");
}

fn flag_val(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

/// M04: proposed routes include only promote-candidate roles.
/// Inconclusive/keep-baseline roles stay out, so promoting the
/// proposal never changes an unproven route.
fn recommend_route(comparison: &Value) -> Value {
    let routes: Vec<Value> = comparison
        .get("verdicts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|v| v.get("verdict").and_then(Value::as_str) == Some("promote-candidate"))
        .map(|v| json!({"role": v.get("role").and_then(Value::as_str).unwrap_or(""), "model": v.get("candidate").and_then(Value::as_str).unwrap_or(""), "provider": "local",
            "suite": v.get("suite").and_then(Value::as_str).unwrap_or(""),
            "prompt_version": v.get("prompt_version").and_then(Value::as_str).unwrap_or(""),
            "schema_version": v.get("schema_version").and_then(Value::as_str).unwrap_or(""),
            "scorer_version": v.get("scorer_version").and_then(Value::as_str).unwrap_or(""),
            "paired": v.get("paired").and_then(Value::as_u64).unwrap_or(0),
            "paired_diff": v.get("paired_diff").and_then(Value::as_i64).unwrap_or(0)}))
        .collect();
    json!({"status": if routes.is_empty() { "no-promotion" } else { "proposed" }, "routes": routes})
}

fn atomic_write(path: &Path, bytes: &str) {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).unwrap_or_else(|e| err_exit(&format!("write tmp: {e}")));
    std::fs::rename(&tmp, path)
        .unwrap_or_else(|e| err_exit(&format!("publish {}: {e}", path.display())));
}

/// M04 promote/rollback: apply a route file atomically, keeping
/// the previous routes as last-known-good. Refuses non-local
/// providers and unknown model names.
fn cmd_eval_route(args: &[String], promote: bool) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let live = dir.join("routes.json");
    let good = dir.join("routes.json.last-known-good");
    if !promote {
        if !good.exists() {
            eprintln!("no last-known-good route to restore");
            std::process::exit(2);
        }
        let bytes = std::fs::read_to_string(&good)
            .unwrap_or_else(|e| err_exit(&format!("read last-known-good: {e}")));
        std::fs::copy(&live, dir.join("routes.json.pre-rollback")).ok();
        atomic_write(&live, &bytes);
        println!("rolled back routes.json to last-known-good");
        return;
    }
    let Some(path) = flag_val(args, "--route") else {
        eprintln!("usage: rainbow eval promote --route FILE");
        std::process::exit(2);
    };
    let route: Value = serde_json::from_str(
        &std::fs::read_to_string(&path).unwrap_or_else(|e| err_exit(&format!("route: {e}"))),
    )
    .unwrap_or_else(|e| err_exit(&format!("route parse: {e}")));
    if route.get("status").and_then(Value::as_str) != Some("proposed") {
        eprintln!("promote refused: route status is not proposed");
        std::process::exit(2);
    }
    for r in route
        .get("routes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        if r.get("provider").and_then(Value::as_str) != Some("local") {
            eprintln!("promote refused: non-local provider");
            std::process::exit(2);
        }
        if r.get("model")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            eprintln!("promote refused: route without model");
            std::process::exit(2);
        }
        for pin in [
            "suite",
            "prompt_version",
            "schema_version",
            "scorer_version",
        ] {
            if r.get(pin).and_then(Value::as_str).is_none_or(str::is_empty) {
                eprintln!("promote refused: route not version-pinned ({pin})");
                std::process::exit(2);
            }
        }
    }
    if live.exists() {
        std::fs::copy(&live, &good)
            .unwrap_or_else(|e| err_exit(&format!("preserve last-known-good: {e}")));
    }
    atomic_write(
        &live,
        &serde_json::to_string_pretty(&route).unwrap_or_default(),
    );
    println!("promoted routes to {}", live.display());
}

fn cmd_eval_recommend(args: &[String]) {
    let (Some(cmp_path), Some(out_path)) =
        (flag_val(args, "--comparison"), flag_val(args, "--out"))
    else {
        eprintln!("usage: rainbow eval recommend --comparison FILE --out FILE");
        std::process::exit(2);
    };
    let cmp: Value = serde_json::from_str(
        &std::fs::read_to_string(&cmp_path)
            .unwrap_or_else(|e| err_exit(&format!("comparison: {e}"))),
    )
    .unwrap_or_else(|e| err_exit(&format!("comparison parse: {e}")));
    std::fs::write(
        &out_path,
        serde_json::to_string_pretty(&recommend_route(&cmp)).unwrap_or_default(),
    )
    .unwrap_or_else(|e| err_exit(&format!("write route: {e}")));
    println!("route proposal written to {out_path}");
}

fn cmd_eval(args: &[String]) {
    match args.first().map(String::as_str) {
        Some("compare") => return cmd_eval_compare(&args[1..]),
        Some("recommend") => return cmd_eval_recommend(&args[1..]),
        Some("promote") => return cmd_eval_route(&args[1..], true),
        Some("rollback") => return cmd_eval_route(&args[1..], false),
        _ => {}
    }
    if args.first().map(String::as_str) != Some("run") {
        eprintln!(
            "usage: rainbow eval run --suite PATH --candidates PATH --out DIR | rainbow eval compare --baseline DIR --candidate DIR --out DIR"
        );
        std::process::exit(2);
    }
    let mut suite_path = String::new();
    let mut cand_path = String::new();
    let mut out_dir = String::new();
    let mut it = args.iter().skip(1);
    while let Some(flag) = it.next() {
        let Some(v) = it.next() else {
            eprintln!("missing value for {flag}");
            std::process::exit(2);
        };
        match flag.as_str() {
            "--suite" => suite_path.clone_from(v),
            "--candidates" => cand_path.clone_from(v),
            "--out" => out_dir.clone_from(v),
            _ => {
                eprintln!("unknown flag {flag}");
                std::process::exit(2);
            }
        }
    }
    let suite: Value = serde_json::from_str(
        &std::fs::read_to_string(&suite_path).unwrap_or_else(|e| err_exit(&format!("suite: {e}"))),
    )
    .unwrap_or_else(|e| err_exit(&format!("suite parse: {e}")));
    let candidates: Value = serde_json::from_str(
        &std::fs::read_to_string(&cand_path)
            .unwrap_or_else(|e| err_exit(&format!("candidates: {e}"))),
    )
    .unwrap_or_else(|e| err_exit(&format!("candidates parse: {e}")));
    if let Err(e) = validate_suite(&suite) {
        eprintln!("eval refused: {e}");
        std::process::exit(2);
    }
    let start = std::time::Instant::now();
    let report = build_report(&suite, &candidates);
    let elapsed_ms = start.elapsed().as_millis();
    std::fs::create_dir_all(&out_dir).unwrap_or_else(|e| err_exit(&format!("out dir: {e}")));
    std::fs::write(
        Path::new(&out_dir).join("report.json"),
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    )
    .unwrap_or_else(|e| err_exit(&format!("write report: {e}")));
    // Timing stays out of report.json so replay diffs are deterministic.
    std::fs::write(
        Path::new(&out_dir).join("timing.json"),
        json!({"elapsed_ms": elapsed_ms}).to_string(),
    )
    .unwrap_or_else(|e| err_exit(&format!("write timing: {e}")));
    println!("eval report written to {out_dir}/report.json");
}

/// L02: Scout candidate stages, in order. Transitions are
/// explicit and budget-checked; the store never touches the
/// `sources` table, so user-added sources are never retired.
fn candidate_stage_count(conn: &Connection, stage: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM candidates WHERE stage=?1",
        [stage],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

fn scout_transition(conn: &Connection, id: i64, to: &str) -> Result<String, String> {
    let Ok(from) = conn.query_row("SELECT stage FROM candidates WHERE id=?1", [id], |r| {
        r.get::<_, String>(0)
    }) else {
        return Err(format!("no candidate {id}"));
    };
    let allowed = matches!(
        (from.as_str(), to),
        ("found" | "resting", "watched")
            | ("watched", "trial" | "resting")
            | ("trial", "kept" | "resting")
    );
    if !allowed {
        return Err(format!("transition {from} -> {to} not allowed"));
    }
    if to == "watched" && candidate_stage_count(conn, "watched") >= 200 {
        return Err("watched budget (200) reached".into());
    }
    if to == "trial" && candidate_stage_count(conn, "trial") >= 10 {
        return Err("trial budget (10) reached".into());
    }
    conn.execute(
        "UPDATE candidates SET stage=?1, updated=?2 WHERE id=?3",
        params![to, now(), id],
    )
    .map_err(|e| e.to_string())?;
    Ok(format!("{from} -> {to}"))
}

/// R02 (learning §2): a discovery sweep measures each candidate
/// against the control (the current sources): which topics would it
/// add to coverage, and does it already have a track record? It
/// reports; transitions stay explicit (`scout promote|rest`).
fn scout_sweep(conn: &Connection) -> Vec<(i64, String, String, String, bool, i64)> {
    let mut covered: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT topic FROM sources WHERE enabled=1")
        && let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0))
    {
        covered.extend(rows.flatten());
    }
    let mut out = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT id,name,url,topic,stage FROM candidates ORDER BY id")
        && let Ok(rows) = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
    {
        for row in rows.flatten() {
            let (id, name, url, topic, stage) = row;
            let new_topic = !covered.contains(&topic);
            let stories: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM stories WHERE url LIKE ?1",
                    [format!("{url}%")],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            out.push((id, name, topic, stage, new_topic, stories));
        }
    }
    out
}

fn cmd_scout(args: &[String]) {
    let conn = open_db();
    match args.first().map(String::as_str) {
        Some("sweep") => {
            for (id, name, topic, stage, new_topic, stories) in scout_sweep(&conn) {
                println!(
                    "#{id} {name} stage={stage} topic={topic} coverage={} stories={stories}",
                    if new_topic { "+new" } else { "dup" }
                );
            }
        }
        Some("add") => {
            let (Some(name), Some(url)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: rainbow scout add <name> <url> [topic] [provenance]");
                std::process::exit(2);
            };
            let topic = args.get(3).map_or("world", String::as_str);
            let provenance = args.get(4).map_or("", String::as_str);
            // Found stage must pass the access rules: no private
            // hosts, no non-http(s), no login-bearing URLs.
            if let Err(e) = check_url(url) {
                eprintln!("scout add refused: {e}");
                std::process::exit(2);
            }
            match conn.execute(
                "INSERT OR IGNORE INTO candidates(name,url,topic,provenance,created,updated) VALUES(?1,?2,?3,?4,?5,?5)",
                params![name, url, topic, provenance, now()],
            ) {
                Ok(_) => println!("candidate recorded: {name}"),
                Err(e) => err_exit(&format!("scout add: {e}")),
            }
        }
        Some("promote" | "rest") => {
            let (Some(id_s), Some(to)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: rainbow scout promote|rest <id> <watched|trial|kept|resting>");
                std::process::exit(2);
            };
            let Ok(id) = id_s.parse::<i64>() else {
                eprintln!("id must be an integer");
                std::process::exit(2);
            };
            match scout_transition(&conn, id, to) {
                Ok(msg) => println!("candidate {id}: {msg}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            }
        }
        _ => {
            if let Ok(mut stmt) =
                conn.prepare("SELECT id,name,url,stage,provenance FROM candidates ORDER BY id")
                && let Ok(rows) = stmt.query_map([], |r| {
                    Ok(format!(
                        "#{} {} {} stage={} via={}",
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?
                    ))
                })
            {
                for row in rows.flatten() {
                    println!("{row}");
                }
            }
        }
    }
}

/// L04: retention prune. Stories older than `days` are removed
/// unless saved. Saved stories and their revisions are retained.
/// Retention prune with errors surfaced, in one transaction so a failed
/// delete cannot leave half-cascaded rows or record a successful prune.
fn try_prune_old_at(conn: &Connection, days: i64, at: i64) -> Result<i64, String> {
    let cutoff = at - days * 86_400;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let orphan_assets: Vec<String> = match tx
        .prepare("SELECT path FROM assets WHERE story_id NOT IN (SELECT id FROM stories)")
    {
        Ok(mut st) => st
            .query_map([], |r| r.get::<_, String>(0))
            .map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    let n: i64 = tx
        .execute(
            "DELETE FROM stories WHERE published < ?1 AND id NOT IN (SELECT story_id FROM saved)",
            [cutoff],
        )
        .map_err(|e| format!("prune stories: {e}"))?
        .try_into()
        .unwrap_or(0);
    // S01: cascade to regeneratable derived rows so the data folder cannot
    // grow from corpses. story_revisions are kept on purpose: citations
    // point at them and the L04 audit counts the orphans.
    for table in [
        "article_texts",
        "research_runs",
        "embeddings",
        "story_summaries",
        "story_comparisons",
        "assets",
        "reads",
        "seen",
    ] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE story_id NOT IN (SELECT id FROM stories)"),
            [],
        )
        .map_err(|e| format!("prune {table}: {e}"))?;
    }
    tx.execute(
        "DELETE FROM feedback WHERE story_id IS NOT NULL AND story_id NOT IN (SELECT id FROM stories)",
        [],
    )
    .map_err(|e| format!("prune feedback: {e}"))?;
    tx.commit().map_err(|e| format!("commit prune: {e}"))?;
    // The rows are gone already; remove the re-encoded media files after a
    // successful commit so an error never loses the only reference first.
    for rel in orphan_assets {
        if safe_asset_rel(&rel) {
            let _ = std::fs::remove_file(data_dir().join("assets").join(&rel));
        }
    }
    Ok(n)
}

/// Jobs are payload-keyed (not `story_id`), so the story cascade above misses
/// them. Bound the table on its own: drop finished (done/failed) jobs older
/// than a week. Recent failures stay for debugging; this caps the re-enqueue
/// churn from failed payloads instead of letting the table grow forever.
fn prune_finished_jobs(conn: &Connection, now_ts: i64) -> i64 {
    let cutoff = now_ts - 7 * 86_400;
    conn.execute(
        "DELETE FROM jobs WHERE status IN ('done','failed') AND COALESCE(done_at, created) < ?1",
        [cutoff],
    )
    .unwrap_or(0)
    .try_into()
    .unwrap_or(0)
}

/// S01: retention window in days. Owner decision 2026-12-30: default 30 so
/// storage stays bounded; `retention.story_days = 0` (or negative) disables
/// pruning.
fn retention_days(entries: &[(String, String)]) -> Option<i64> {
    let days = entries
        .iter()
        .find(|(k, _)| k == "retention.story_days")
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .unwrap_or(30);
    (days > 0).then_some(days)
}

/// S01: prune at most once a day; pure so the gate is testable without a
/// config file or clock.
fn auto_prune_due(last_prune: i64, now_ts: i64) -> bool {
    now_ts - last_prune >= 86_400
}

/// S01: prune at most once a day, gated by the maintenance table so restarts
/// and frequent scheduler ticks cannot churn the DELETEs. Returns the number
/// of stories removed.
fn auto_prune_if_due(conn: &Connection, now_ts: i64) -> i64 {
    let Some(days) = retention_days(&config_entries()) else {
        return 0;
    };
    let last = maintenance_value(conn, "last_auto_prune")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    if !auto_prune_due(last, now_ts) {
        return 0;
    }
    match try_prune_old_at(conn, days, now_ts) {
        Ok(n) => {
            if !set_maintenance_value(conn, "last_auto_prune", &now_ts.to_string()) {
                eprintln!("auto-prune: could not record last_auto_prune");
            }
            n
        }
        Err(e) => {
            eprintln!("auto-prune failed (will retry next tick): {e}");
            0
        }
    }
}

/// G1: bound `story_revisions` at most once a day, gated by the
/// maintenance table so it runs even when retention is disabled. Returns
/// the pair (`stubbed`, `orphan_dropped`).
fn bound_revisions_if_due(conn: &Connection, now_ts: i64) -> (usize, usize) {
    let last = maintenance_value(conn, "last_revision_bound")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    if !auto_prune_due(last, now_ts) {
        return (0, 0);
    }
    match bound_story_revisions(conn, now_ts, 5, 30) {
        Ok(res) => {
            if !set_maintenance_value(conn, "last_revision_bound", &now_ts.to_string()) {
                eprintln!("revision bounding: could not record last_revision_bound");
            }
            res
        }
        Err(e) => {
            eprintln!("revision bounding failed (will retry next tick): {e}");
            (0, 0)
        }
    }
}

/// L04 cited-passage retention audit: counts stories older than
/// `days` (total and saved), preserved prior revisions, and
/// orphaned revisions whose story was pruned. Orphans are a
/// warning, not an error: citations to pruned stories lose their
/// passage unless the revision was kept.
fn retention_audit(conn: &Connection, now: i64, days: i64) -> (i64, i64, i64, i64) {
    let cutoff = now - days * 86_400;
    let q = |sql: &str| -> i64 { conn.query_row(sql, [cutoff], |r| r.get(0)).unwrap_or(0) };
    let old_total = q("SELECT COUNT(*) FROM stories WHERE published < ?1");
    let old_saved = q(
        "SELECT COUNT(*) FROM stories WHERE published < ?1 AND id IN (SELECT story_id FROM saved)",
    );
    let revisions = conn
        .query_row("SELECT COUNT(*) FROM story_revisions", [], |r| r.get(0))
        .unwrap_or(0);
    let orphans = conn
        .query_row(
            "SELECT COUNT(*) FROM story_revisions WHERE story_id NOT IN (SELECT id FROM stories)",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    (old_total, old_saved, revisions, orphans)
}

/// L04: sanitized JSON export: sources, saved ids and explicit
/// preferences only. No bodies, feedback or learned state leaves.
fn sanitized_export(conn: &Connection) -> String {
    let mut sources = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT name,url,topic,enabled FROM sources ORDER BY name")
        && let Ok(rows) = st.query_map([], |r| {
            Ok(json!({"name": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "topic": r.get::<_, String>(2)?, "enabled": r.get::<_, i64>(3)? != 0}))
        })
    {
        sources.extend(rows.flatten());
    }
    let mut saved = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT story_id FROM saved ORDER BY saved_at")
        && let Ok(rows) = st.query_map([], |r| r.get::<_, i64>(0))
    {
        saved.extend(rows.flatten());
    }
    let mut prefs = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT topic,weight FROM preferences ORDER BY topic")
        && let Ok(rows) = st.query_map([], |r| {
            Ok(json!({"topic": r.get::<_, String>(0)?, "weight": r.get::<_, i64>(1)?}))
        })
    {
        prefs.extend(rows.flatten());
    }
    json!({"sources": sources, "saved": saved, "preferences": prefs}).to_string()
}

/// X01 seam: expiring, revocable LAN pairing. Only the hash of a
/// short code is stored; validation checks expiry and revocation.
/// HTTPS is required for LAN pairing (architecture §5); this seam
/// does not change host networking.
/// T27: compact SHA-256 for pairing/session hashes (std-only).
#[allow(
    clippy::many_single_char_names,
    clippy::unreadable_literal,
    clippy::too_many_lines,
    clippy::needless_range_loop,
    clippy::cast_possible_truncation
)]
fn sha256_hex(input: &str) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut data = input.as_bytes().to_vec();
    let bit_len = (data.len() as u64) * 8;
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in data.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, val) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(val);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{word:08x}"));
    }
    out
}

fn pair_rate_allowed(state: &mut Option<(i64, u32)>, now_ts: i64) -> bool {
    match *state {
        Some((start, count)) if now_ts - start < 60 => {
            if count >= 10 {
                false
            } else {
                *state = Some((start, count + 1));
                true
            }
        }
        _ => {
            *state = Some((now_ts, 1));
            true
        }
    }
}
static PAIR_RATE: Mutex<Option<(i64, u32)>> = Mutex::new(None);

fn issue_pairing(conn: &Connection, label: &str) -> (i64, String) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::from(d.subsec_nanos()));
    let code = format!(
        "{:016x}",
        nanos ^ (u64::from(std::process::id()) << 32) ^ now().cast_unsigned()
    );
    let hash = sha256_hex(&code);
    conn.execute(
        "INSERT INTO pairings(code_hash,label,created,expires) VALUES(?1,?2,?3,?4)",
        params![hash, label, now(), now() + 15 * 60],
    )
    .ok();
    (conn.last_insert_rowid(), code)
}

/// T12: after a short pairing code is accepted, issue a browser session
/// token (32 hex chars from /dev/urandom) as its own expiring pairing row.
/// G10: read 16 random bytes from `src` and hex-encode them. Split out from
/// the urandom open so the failure path is injectable in tests.
fn session_token_from<R: Read>(src: &mut R) -> Option<String> {
    let mut bytes = [0u8; 16];
    src.read_exact(&mut bytes).ok()?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{b:02x}"));
    }
    Some(out)
}

/// G10: fail closed. There is deliberately no clock+pid fallback: a
/// guessable session token is worse than no session at all. If
/// /dev/urandom is unavailable or unreadable, return None and let the
/// caller refuse pairing with 503 instead of minting a weak cookie.
fn random_session_token() -> Option<String> {
    let mut f = std::fs::File::open("/dev/urandom").ok()?;
    session_token_from(&mut f)
}
fn issue_session(conn: &Connection) -> Option<String> {
    let token = random_session_token()?;
    let hash = sha256_hex(&token);
    let _ = conn.execute(
        "INSERT INTO pairings(code_hash,label,created,expires) VALUES(?1,'browser session',?2,?3)",
        params![hash, now(), now() + 30 * 86_400],
    );
    Some(token)
}

fn pair_page_html() -> String {
    "<div class=\"page-head\"><h1 class=\"page-title\">Pair this device</h1><p>LAN media access</p></div>\
<div class=\"panel panel-flush\"><p class=\"note\">Run <code>rainbow pair phone</code> on the server, then enter the 15-minute code here. Pairing enables media on this device for 30 days. Use HTTPS for pairing on networks you do not fully trust.</p><form class=\"inline-form\" data-action=\"pair\"><input id=\"pair-code\" placeholder=\"Pairing code\" aria-label=\"Pairing code\" autocomplete=\"off\" required><button>Pair device</button></form><div id=\"pair-ans\"></div></div>".to_string()
}

fn pairing_valid(conn: &Connection, code: &str) -> bool {
    let hash = sha256_hex(code);
    conn.query_row(
        "SELECT expires,revoked FROM pairings WHERE code_hash=?1",
        [&hash],
        |r| Ok(r.get::<_, i64>(0)? < now() || r.get::<_, i64>(1)? != 0),
    )
    .is_ok_and(|bad| !bad)
}

/// One-time pairing code: a valid code is revoked when it is redeemed, so
/// observing the code later cannot mint another 30-day session.
fn consume_pairing(conn: &Connection, code: &str) -> bool {
    let hash = sha256_hex(code);
    conn.execute(
        "UPDATE pairings SET revoked=1 WHERE code_hash=?1 AND revoked=0 AND expires>=?2",
        params![hash, now()],
    )
    .is_ok_and(|n| n == 1)
}

fn cmd_pair(args: &[String]) {
    let conn = open_db();
    match args.first().map(String::as_str) {
        Some("revoke") => {
            let Ok(id) = args.get(1).map_or("", String::as_str).parse::<i64>() else {
                eprintln!("usage: rainbow pair revoke <id>");
                std::process::exit(2);
            };
            conn.execute("UPDATE pairings SET revoked=1 WHERE id=?1", [id])
                .ok();
            println!("pairing {id} revoked");
        }
        Some("list") => {
            if let Ok(mut st) =
                conn.prepare("SELECT id,label,expires,revoked FROM pairings ORDER BY id")
                && let Ok(rows) = st.query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                    ))
                })
            {
                for r in rows.flatten() {
                    println!("{} | {} | expires={} revoked={}", r.0, r.1, r.2, r.3);
                }
            }
        }
        _ => {
            let (id, code) = issue_pairing(&conn, args.first().map_or("device", String::as_str));
            println!("pairing {id} code {code} (expires in 15 minutes; pair over HTTPS only)");
        }
    }
}

fn cmd_export_data() {
    let conn = open_db();
    println!("{}", sanitized_export(&conn));
}

/// L03: per-source anomaly baseline. A source is anomalous when
/// its last 24h volume is at least 3x its prior 7-day daily
/// average and at least 5 stories, or when it has no stories in
/// 24h despite having >5 older ones. Returns (source, recent,
/// baseline daily average).
#[allow(clippy::cast_precision_loss)]
fn source_anomalies(conn: &Connection, now: i64) -> Vec<(String, i64, f64)> {
    let mut out = Vec::new();
    let Ok(mut st) = conn.prepare("SELECT name FROM sources ORDER BY name") else {
        return out;
    };
    let names: Vec<String> = st
        .query_map([], |r| r.get(0))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    drop(st);
    for name in names {
        let count = |from: i64, to: i64| -> i64 {
            conn.query_row(
                "SELECT COUNT(*) FROM stories WHERE source=?1 AND published>=?2 AND published<?3",
                params![name, from, to],
                |r| r.get(0),
            )
            .unwrap_or(0)
        };
        let recent = count(now - 86_400, now + 1);
        let prior = count(now - 8 * 86_400, now - 86_400);
        let baseline = prior as f64 / 7.0;
        let silent = recent == 0 && prior >= 5;
        let spike = recent >= 5 && recent as f64 >= 3.0 * baseline.max(1.0);
        if silent || spike {
            out.push((name, recent, baseline));
        }
    }
    out
}

/// L04: low-disk guard. Parses `df -k -P` output (4th field of the
/// last line is available KiB). Ingest stops writing before any
/// read path is affected when free space drops below the floor.
fn parse_df_available_kb(output: &str) -> Option<i64> {
    output
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty() && !l.starts_with("Filesystem"))
        .and_then(|l| l.split_whitespace().nth(3))
        .and_then(|v| v.parse::<i64>().ok())
}

fn available_kb(path: &std::path::Path) -> Option<i64> {
    let out = std::process::Command::new("df")
        .args(["-k", "-P", &path.to_string_lossy()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_df_available_kb(&String::from_utf8_lossy(&out.stdout))
}

const MIN_FREE_KB: i64 = 10_000; // 10 MiB floor for writes

fn disk_writes_ok(path: &std::path::Path) -> bool {
    // Fail closed: if disk headroom cannot be determined, do not write.
    available_kb(path).is_some_and(|kb| kb >= MIN_FREE_KB)
}

/// G18: weekly cheap integrity pass on the live DB, gated by a maintenance
/// key so the per-tick scheduler does not repeat it. The scheduled drill
/// verifies backups with the full `integrity_check`; this checks the live DB
/// between drills and lands in the journal each week.
fn weekly_quick_check(conn: &Connection, now_ts: i64) -> Option<String> {
    if let Some(v) = maintenance_value(conn, "last_quick_check")
        && let Ok(ts) = v.parse::<i64>()
        && now_ts - ts < 7 * 86_400
    {
        return None;
    }
    let msg = match quick_check_db(conn) {
        Ok(()) => format!("weekly quick_check ok at {now_ts}"),
        Err(e) => format!("weekly quick_check FAILED: {e}"),
    };
    let _ = set_maintenance_value(conn, "last_quick_check", &now_ts.to_string());
    Some(msg)
}

fn cmd_maintain(args: &[String]) {
    if args.first().map(String::as_str) == Some("health") {
        let conn = open_db();
        let anomalies = source_anomalies(&conn, now());
        if anomalies.is_empty() {
            println!("no source anomalies");
        }
        for (name, recent, baseline) in anomalies {
            println!("anomaly: {name} recent={recent} baseline/day={baseline:.1}");
        }
        return;
    }
    if args.first().map(String::as_str) == Some("disk") {
        match available_kb(&data_dir()) {
            Some(kb) => println!("free={kb} KiB (write floor {MIN_FREE_KB} KiB)"),
            None => println!("free=unknown (df unavailable); writes blocked (fail-closed)"),
        }
        return;
    }
    if args.first().map(String::as_str) == Some("audit") {
        let Ok(days) = args.get(1).map_or("", String::as_str).parse::<i64>() else {
            eprintln!("days must be an integer");
            std::process::exit(2);
        };
        let conn = open_db();
        let (old, saved, revs, orphans) = retention_audit(&conn, now(), days);
        println!("older than {days} days: {old} stories ({saved} saved)");
        println!("prior revisions retained: {revs}");
        println!("orphaned revisions (story pruned): {orphans}");
        return;
    }
    if args.first().map(String::as_str) == Some("vacuum") {
        // Nightly compaction (architecture §9), after prune/backup.
        let conn = open_db();
        conn.execute_batch("VACUUM")
            .unwrap_or_else(|e| err_exit(&format!("vacuum: {e}")));
        println!("vacuum ok");
        return;
    }
    if args.first().map(String::as_str) == Some("revisions") {
        // G1: manual bound pass (newest 5 full, older stubbed, saved kept,
        // orphans older than 30 days dropped). Also records the daily gate
        // so the scheduler does not repeat the same day.
        let conn = open_db();
        let ts = now();
        match bound_story_revisions(&conn, ts, 5, 30) {
            Ok((stubbed, dropped)) => {
                println!("revision bounding: stubbed={stubbed} orphan_dropped={dropped}");
                if !set_maintenance_value(&conn, "last_revision_bound", &ts.to_string()) {
                    eprintln!("revision bounding: could not record last_revision_bound");
                }
            }
            Err(e) => err_exit(&format!("revision bounding failed: {e}")),
        }
        return;
    }
    if args.first().map(String::as_str) != Some("prune") {
        eprintln!(
            "usage: rainbow maintain prune <days> | revisions | health | disk | audit <days> | vacuum"
        );
        std::process::exit(2);
    }
    let Ok(days) = args.get(1).map_or("", String::as_str).parse::<i64>() else {
        eprintln!("days must be an integer");
        std::process::exit(2);
    };
    let conn = open_db();
    match try_prune_old_at(&conn, days, now()) {
        Ok(n) => println!("pruned {n} stories older than {days} days (saved kept)"),
        Err(e) => err_exit(&format!("prune failed: {e}")),
    }
}

fn maintenance_value(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM maintenance WHERE key=?1", [key], |r| {
        r.get::<_, String>(0)
    })
    .ok()
}
fn set_maintenance_value(conn: &Connection, key: &str, value: &str) -> bool {
    conn.execute(
        "INSERT INTO maintenance(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )
    .is_ok()
}

/// T16: the private weekly report stays in the data folder (never the repo).
fn render_private_report(conn: &Connection, now_ts: i64) -> String {
    use std::fmt::Write as _;
    let stories: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| r.get(0))
        .unwrap_or(0);
    let sources: i64 = conn
        .query_row("SELECT COUNT(*) FROM sources", [], |r| r.get(0))
        .unwrap_or(0);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Rainbow private report\n\nGenerated at epoch {now_ts}. Stays in the data folder."
    );
    let _ = writeln!(
        out,
        "\n## Inventory\n\n- stories: {stories}\n- sources: {sources}"
    );
    let _ = writeln!(out, "\n## Source health");
    if let Ok(mut st) =
        conn.prepare("SELECT name,last_status,last_checked FROM sources ORDER BY name")
        && let Ok(rows) = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, i64>(2).unwrap_or(0),
            ))
        })
    {
        for (name, status, checked) in rows.flatten() {
            let flag = if status == "ok" || status == "not-modified" {
                ""
            } else {
                "  <-- check"
            };
            let _ = writeln!(
                out,
                "- {name}: {} ({} ago){flag}",
                if status.is_empty() { "never" } else { &status },
                relative_time(checked, now_ts)
            );
        }
    }
    let mut topics: Vec<(String, i64)> = Vec::new();
    if let Ok(mut st) =
        conn.prepare("SELECT topic,COUNT(*) FROM stories GROUP BY topic ORDER BY COUNT(*) ASC")
        && let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
    {
        topics.extend(rows.flatten());
    }
    let _ = writeln!(out, "\n## Coverage by topic (thin topics first)");
    for (t, n) in &topics {
        let _ = writeln!(out, "- {t}: {n}");
    }
    let _ = writeln!(out, "\n## Experiments");
    if let Ok(mut st) = conn
        .prepare("SELECT id,topic,delta,state,started FROM experiments ORDER BY id DESC LIMIT 10")
        && let Ok(rows) = st.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })
    {
        let mut any = false;
        for (id, topic, delta, state, started) in rows.flatten() {
            any = true;
            let _ = writeln!(
                out,
                "- #{id} {topic} delta={delta} state={state} started {} ago",
                relative_time(started, now_ts)
            );
        }
        if !any {
            let _ = writeln!(out, "- none yet");
        }
    }
    let candidates = scout_sweep(conn);
    let _ = writeln!(out, "\n## Scout candidates ({})", candidates.len());
    for (id, name, topic, stage, new_topic, stories) in candidates.iter().take(20) {
        let _ = writeln!(
            out,
            "- #{id} {name} [{topic}] stage={stage} coverage={} stories={stories}",
            if *new_topic { "new" } else { "existing" }
        );
    }
    if let Some(alarm) = narrowing_alarm(conn) {
        let _ = writeln!(out, "\n## Narrowing alarm\n\n- {alarm}");
    }
    if let Some(id) = weekly_worth_it(conn, now_ts) {
        let title: String = conn
            .query_row("SELECT title FROM stories WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "\n## Was this worth your time?\n\n- story #{id}: {title}"
        );
    }
    out
}

fn write_private_report(conn: &Connection, now_ts: i64, dir: &Path) -> std::path::PathBuf {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("private-report.md");
    let _ = std::fs::write(&path, render_private_report(conn, now_ts));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    path
}

/// Bounded self-improvement housekeeping: finalize due experiments, maybe
/// propose one small experiment from recent explicit signals, run a Scout
/// sweep and write the private report at most once a day.
fn maintenance_tick(conn: &Connection, now_ts: i64) -> String {
    let mut actions = Vec::new();
    let live: Vec<i64> = conn
        .prepare("SELECT id FROM experiments WHERE state='live' ORDER BY id")
        .ok()
        .map_or_default(|mut st| {
            st.query_map([], |r| r.get::<_, i64>(0))
                .map_or_default(|it| it.filter_map(Result::ok).collect())
        });
    for id in live {
        match finalize_experiment(conn, id, now_ts) {
            Ok(msg) => actions.push(msg),
            Err(e) => actions.push(format!("experiment {id}: {e}")),
        }
    }
    let any_live: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM experiments WHERE state='live'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if any_live == 0 {
        // Only propose when at least one topic has >= 3 recent explicit signals.
        let mut topics: HashSet<String> = HashSet::new();
        if let Ok(mut st) = conn.prepare("SELECT DISTINCT stories.topic FROM feedback JOIN stories ON stories.id=feedback.story_id WHERE feedback.created>=?1")
            && let Ok(rows) = st.query_map([now_ts - 14 * 86_400], |r| r.get::<_, String>(0))
        {
            topics.extend(rows.flatten());
        }
        for topic in topics {
            if let Some((pos, neg)) = recent_signals(conn, &topic, now_ts)
                && pos + neg >= 3
            {
                let delta = match pos.cmp(&neg) {
                    std::cmp::Ordering::Greater => 1,
                    std::cmp::Ordering::Less => -1,
                    std::cmp::Ordering::Equal => 0,
                };
                if delta != 0
                    && frozen_day_check(conn, &topic, delta)
                    && let Ok(id) = start_experiment(conn, &topic, delta, now_ts)
                {
                    actions.push(format!("experiment {id} started: {topic} delta={delta}"));
                    break;
                }
            }
        }
    }
    let _ = scout_sweep(conn);
    let last_report: i64 = maintenance_value(conn, "last_report")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if now_ts - last_report >= 86_400 {
        write_private_report(conn, now_ts, &data_dir());
        set_maintenance_value(conn, "last_report", &now_ts.to_string());
        actions.push("private report written".into());
    }
    if actions.is_empty() {
        "no changes".into()
    } else {
        actions.join("; ")
    }
}

fn worth_it_html(conn: &Connection, now_ts: i64) -> String {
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

/// L01: once a week, one older story asks "was this worth your
/// time?" Deterministic pick by week number; already-answered
/// stories are skipped. Optional answer via /api/feedback.
fn weekly_worth_it(conn: &Connection, now: i64) -> Option<i64> {
    let mut stmt = conn
        .prepare(
            "SELECT id FROM stories WHERE published>0 AND published<=?1 AND id NOT IN \
         (SELECT story_id FROM feedback WHERE kind IN ('worth-it','not-worth-it')) ORDER BY id",
        )
        .ok()?;
    let rows: Vec<i64> = stmt
        .query_map([now - 604_800], |r| r.get(0))
        .ok()?
        .collect::<Result<_, _>>()
        .ok()?;
    if rows.is_empty() {
        return None;
    }
    let idx = usize::try_from(now.div_euclid(604_800)).unwrap_or(0) % rows.len();
    Some(rows[idx])
}

/// L01 drift guard: narrowing alarm when the recent feed collapses
/// to a single topic. Returns the alarm text, if any.
fn narrowing_alarm(conn: &Connection) -> Option<String> {
    let mut stmt = conn
        .prepare("SELECT topic FROM stories ORDER BY id DESC LIMIT 20")
        .ok()?;
    let topics: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .ok()?
        .collect::<Result<_, _>>()
        .ok()?;
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for topic in &topics {
        *counts.entry(topic.as_str()).or_default() += 1;
    }
    let dominant = counts.values().max().copied().unwrap_or(0);
    if topics.len() >= 10 && dominant * 5 >= topics.len() * 4 {
        Some(format!(
            "narrowing alarm: {dominant} of last {} stories share one topic",
            topics.len()
        ))
    } else {
        None
    }
}

fn cmd_worth_it() {
    let conn = open_db();
    match weekly_worth_it(&conn, now()) {
        Some(id) => println!(
            "was this worth your time? story {id} (answer: POST /api/feedback kind worth-it|not-worth-it)"
        ),
        None => println!("no weekly worth-it prompt due"),
    }
}

fn cmd_drift() {
    let conn = open_db();
    match narrowing_alarm(&conn) {
        Some(a) => println!("{a}"),
        None => println!("no drift alarm"),
    }
}

fn cmd_prefer(args: &[String]) {
    let (Some(topic), Some(w)) = (args.first(), args.get(1)) else {
        eprintln!("usage: rainbow prefer <topic> <weight -5..5>");
        std::process::exit(2);
    };
    let Ok(w) = w.parse::<i64>() else {
        eprintln!("weight must be an integer");
        std::process::exit(2);
    };
    let conn = open_db();
    set_preference(&conn, topic, w);
    println!("preference set: {topic} = {}", w.clamp(-5, 5));
}

fn cmd_diary(args: &[String]) {
    let conn = open_db();
    if args.first().map(String::as_str) == Some("undo") {
        let Ok(id) = args.get(1).map_or("", String::as_str).parse::<i64>() else {
            eprintln!("usage: rainbow diary undo <id>");
            std::process::exit(2);
        };
        println!(
            "{}",
            if undo_diary(&conn, id) {
                "undone"
            } else {
                "nothing to undo"
            }
        );
        return;
    }
    if let Ok(mut stmt) =
        conn.prepare("SELECT id,version,kind,topic,text,undone FROM diary ORDER BY id DESC")
        && let Ok(rows) = stmt.query_map([], |r| {
            Ok(format!(
                "#{} v{} {} {} {} {}",
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                if r.get::<_, i64>(5)? != 0 {
                    "(undone)"
                } else {
                    ""
                }
            ))
        })
    {
        for row in rows.flatten() {
            println!("{row}");
        }
    }
}

/// L01: learned state is derived from `feedback` (see `topic_delta`)
/// plus non-preference diary entries. Reset clears both so learned
/// deltas actually return to 0; explicit preferences and their
/// diary entries are kept untouched.
fn reset_learned_state(conn: &Connection) {
    let _ = conn.execute("DELETE FROM feedback", []);
    let _ = conn.execute("DELETE FROM diary WHERE kind != 'preference'", []);
}

fn cmd_learning(args: &[String]) {
    if args.first().map(String::as_str) != Some("reset") {
        eprintln!(
            "usage: rainbow learning reset  # clears learned state, keeps explicit preferences"
        );
        std::process::exit(2);
    }
    let conn = open_db();
    reset_learned_state(&conn);
    println!("learned state reset (explicit preferences kept)");
}

fn claim_job(conn: &Connection, owner: &str, now: i64) -> Option<i64> {
    // Atomic claim: the SELECT and the lease UPDATE are one statement, so
    // two workers racing over SQLite can never both claim the same job.
    conn.query_row(
        "UPDATE jobs SET status='leased', lease_owner=?1, lease_until=?2, attempts=attempts+1 \
         WHERE id = (SELECT id FROM jobs WHERE status='queued' OR (status='leased' AND lease_until<?3) ORDER BY id LIMIT 1) \
         AND (status='queued' OR (status='leased' AND lease_until<?3)) RETURNING id",
        params![owner, now + 60, now],
        |r| r.get(0),
    )
    .ok()
}
/// Return a leased job to `queued` for retry, or mark it `failed`
/// once it has used its attempts. Owner-checked like `commit_job`.
fn fail_job(conn: &Connection, id: i64, owner: &str, now: i64, max_attempts: i64) -> bool {
    let attempts: Option<i64> = conn
        .query_row(
            "SELECT attempts FROM jobs WHERE id=?1 AND status='leased' AND lease_owner=?2",
            params![id, owner],
            |r| r.get(0),
        )
        .ok();
    let Some(attempts) = attempts else {
        return false;
    };
    let target = if attempts < max_attempts {
        "queued"
    } else {
        "failed"
    };
    conn.execute(
        "UPDATE jobs SET status=?1, lease_owner=NULL, lease_until=0, done_at=CASE WHEN ?1='failed' THEN ?4 ELSE done_at END WHERE id=?2 AND status='leased' AND lease_owner=?3",
        params![target, id, owner, now],
    )
    .is_ok_and(|n| n == 1)
}

/// G13: return every lease whose owner ends with `owner_suffix` (the
/// shutting-down process's ":<pid>") to the queue, so the next process
/// resumes the work immediately instead of waiting out the 60 s lease
/// expiry. Jobs that already used their attempts are marked failed
/// instead, so a job killed on every deploy eventually stops coming back.
/// Returns (requeued, failed).
fn requeue_leases(conn: &Connection, owner_suffix: &str, now: i64) -> (usize, usize) {
    let pattern = format!("%{owner_suffix}");
    let requeued = conn
        .execute(
            "UPDATE jobs SET status='queued', lease_owner=NULL, lease_until=0 \
             WHERE status='leased' AND lease_owner LIKE ?1 AND attempts < ?2",
            params![pattern, MAX_JOB_ATTEMPTS],
        )
        .unwrap_or(0);
    let failed = conn
        .execute(
            "UPDATE jobs SET status='failed', lease_owner=NULL, lease_until=0, done_at=?2 \
             WHERE status='leased' AND lease_owner LIKE ?1 AND attempts >= ?3",
            params![pattern, now, MAX_JOB_ATTEMPTS],
        )
        .unwrap_or(0);
    (requeued, failed)
}

/// Claim and run one job. Unknown kinds fail and are retried up to
/// `MAX_JOB_ATTEMPTS`, then marked failed; known kinds commit.
/// Returns the job id, or `None` when there is nothing to claim.
/// T15: research computation, shared by the job worker and old direct
/// callers. Returns the same grounded answer/citations JSON shape.
fn research_story(conn: &Connection, id: i64) -> Value {
    let s = get_story(conn, id);
    let s_for_model = s.clone();
    let mut ans = match s {
        Some(st) => {
            let body = display_body(conn, &st);
            let bounded: String = body.chars().take(3000).collect();
            let truncated = body.chars().count() > 3000;
            let mut cit = json!({"story_id": st.id, "revision": st.revision, "title": st.title, "url": st.url});
            if let Some(first) = body
                .split('.')
                .next()
                .map(str::trim)
                .filter(|x| !x.is_empty())
                && let Some((start, end)) = find_evidence(&body, first)
            {
                let ev = EvidencePassage {
                    story_id: st.id,
                    revision: st.revision,
                    start,
                    end,
                    excerpt: first.to_string(),
                };
                if validate_evidence(&body, &ev)
                    && let Some(obj) = cit.as_object_mut()
                {
                    obj.insert("start".into(), json!(start));
                    obj.insert("end".into(), json!(end));
                    obj.insert("excerpt".into(), json!(first));
                    obj.insert("checked".into(), json!(true));
                }
            }
            json!({"answer": format!("Evidence for revision {}:{}{}", st.revision, if truncated { " (excerpt bounded to first 3000 characters)" } else { "" }, bounded), "citations": [cit]})
        }
        None => json!({"answer": "Story not found.", "citations": []}),
    };
    let entries = config_entries();
    let (strategy, mut fallback) = resolve_strategy(&entries, conn, "research", now());
    if strategy == "model" {
        // Grounded only on the requested story's stored text;
        // any failure keeps the extractive evidence answer.
        if let (Some(pr), Some(st), Some((_, sys))) = (
            provider_for(&entries, "research"),
            s_for_model,
            prompt_for("research"),
        ) {
            let body = display_body(conn, &st);
            match chat_completion(
                &pr.endpoint,
                &pr.model,
                sys,
                &format!(
                    "Story {} (revision {}): {}\n\nText:\n{}",
                    st.id, st.revision, st.title, body
                ),
            ) {
                Some(reply) => {
                    if let Some(obj) = ans.as_object_mut() {
                        obj.insert("answer".into(), Value::String(reply));
                    }
                }
                None => fallback = Some("model call failed"),
            }
        }
    }
    if let Some(obj) = ans.as_object_mut() {
        obj.insert(
            "strategy".into(),
            Value::String(
                if fallback.is_some() && strategy == "model" {
                    "extractive"
                } else {
                    strategy
                }
                .into(),
            ),
        );
        if let Some(reason) = fallback {
            obj.insert("fallback".into(), Value::String(reason.into()));
        }
    }
    ans
}

fn write_research_result(conn: &Connection, story_id: i64, ans: &Value) -> Result<(), String> {
    let answer = ans.get("answer").and_then(Value::as_str).unwrap_or("");
    let citations = ans
        .get("citations")
        .cloned()
        .unwrap_or_else(|| json!([]))
        .to_string();
    conn.execute(
        "INSERT INTO research_runs(story_id,status,answer,citations,updated) VALUES(?1,'done',?2,?3,?4) ON CONFLICT(story_id) DO UPDATE SET status='done',answer=excluded.answer,citations=excluded.citations,updated=excluded.updated",
        params![story_id, answer, citations, now()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn research_result(conn: &Connection, story_id: i64) -> Option<Value> {
    conn.query_row(
        "SELECT status,answer,citations,updated FROM research_runs WHERE story_id=?1",
        [story_id],
        |r| {
            let status: String = r.get(0)?;
            let answer: String = r.get(1)?;
            let citations: String = r.get(2)?;
            let updated: i64 = r.get(3)?;
            Ok(json!({
                "status": status,
                "answer": answer,
                "citations": serde_json::from_str::<Value>(&citations).unwrap_or_else(|_| json!([])),
                "updated": updated
            }))
        },
    )
    .ok()
}
fn enqueue_research(conn: &Connection, story_id: i64) -> i64 {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM jobs WHERE kind='research' AND payload=?1 AND status IN ('queued','leased') ORDER BY id LIMIT 1",
            [story_id.to_string()],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        return id;
    }
    enqueue_job(conn, "research", &story_id.to_string())
}
fn spawn_job_worker(stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        loop {
            for _ in 0..2 {
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let conn = open_db();
            let mut ran = 0;
            // G13: pid-suffixed owner so shutdown requeues this process's
            // leases and no other's.
            let owner = format!("job-worker:{}", std::process::id());
            while ran < 5 && run_one_job(&conn, &owner, now()).is_some() {
                ran += 1;
            }
        }
    });
}

#[allow(clippy::too_many_lines)]
fn run_one_job(conn: &Connection, owner: &str, now: i64) -> Option<i64> {
    let id = claim_job(conn, owner, now)?;
    let kind: String = conn
        .query_row("SELECT kind FROM jobs WHERE id=?1", params![id], |r| {
            r.get(0)
        })
        .unwrap_or_default();
    if kind == "ingest" {
        if cmd_ingest(&[]) {
            commit_job(conn, id, owner, now);
        } else {
            // Low disk refused the work: retry later instead of claiming done.
            fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
        }
    } else if kind == "research" {
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && get_story(conn, story_id).is_some()
        {
            let ans = research_story(conn, story_id);
            if !commit_with_result(conn, id, owner, now, |c| {
                write_research_result(c, story_id, &ans)
            }) {
                fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
            }
        } else {
            fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
        }
    } else if kind == "summary" {
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && let Some(story) = get_story(conn, story_id)
            && let Some((body, model, citations)) = generate_summary(conn, &story)
        {
            if !commit_with_result(conn, id, owner, now, |c| {
                write_summary(c, story_id, story.revision, &body, &model, &citations)
            }) {
                fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
            }
        } else {
            fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
        }
    } else if kind == "comparison" {
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && let Some(story) = get_story(conn, story_id)
            && let Some((body, model, citations)) = generate_comparison(conn, &story)
        {
            if !commit_with_result(conn, id, owner, now, |c| {
                write_comparison(c, story_id, story.revision, &body, &model, &citations)
            }) {
                fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
            }
        } else {
            fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
        }
    } else if kind == "cluster" {
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        // Payload is the canonical URL-pair key (pipe-joined; '|' never
        // appears in a valid URL).
        let computed = payload.split_once('|').and_then(|(au, bu)| {
            let (a, b) = (story_by_url(conn, au)?, story_by_url(conn, bu)?);
            let (same, model) = generate_cluster_verdict(conn, &a, &b)?;
            Some((a.url, b.url, same, model))
        });
        if let Some((au, bu, same, model)) = computed {
            if !commit_with_result(conn, id, owner, now, |c| {
                write_cluster_judgment(c, &au, &bu, same, &model)
            }) {
                fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
            }
        } else {
            fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
        }
    } else if kind == "article" {
        // Backlog drain: one guarded fetch attempt per story; the success or
        // failure row commits atomically with the job completion.
        let payload: String = conn
            .query_row("SELECT payload FROM jobs WHERE id=?1", [id], |r| r.get(0))
            .unwrap_or_default();
        if let Ok(story_id) = payload.trim().parse::<i64>()
            && let Some(story) = get_story(conn, story_id)
            && !has_full_article(conn, story_id)
        {
            let attempt = fetch_article_text(&story.url);
            if !commit_with_result(conn, id, owner, now, |c| match &attempt {
                Ok(text) => write_article_success(c, story_id, &story.url, text),
                Err(e) => write_article_failure(c, story_id, &story.url, e),
            }) {
                fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
            }
        } else {
            fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
        }
    } else if kind == "ping" {
        commit_job(conn, id, owner, now);
    } else {
        fail_job(conn, id, owner, now, MAX_JOB_ATTEMPTS);
    }
    Some(id)
}

const MAX_JOB_ATTEMPTS: i64 = 3;

fn commit_job(conn: &Connection, id: i64, owner: &str, now: i64) -> bool {
    conn.execute("UPDATE jobs SET status='done', done_at=?1 WHERE id=?2 AND status='leased' AND lease_owner=?3", (now, id, owner)).is_ok_and(|n| n == 1)
}

/// Write a job's result and complete the job in one lease-checked
/// transaction. A stale owner cannot overwrite another worker's result or
/// complete a job it no longer owns.
fn commit_with_result<F>(conn: &Connection, id: i64, owner: &str, now: i64, write: F) -> bool
where
    F: FnOnce(&Connection) -> Result<(), String>,
{
    let Ok(tx) = conn.unchecked_transaction() else {
        return false;
    };
    let lease_count: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE id=?1 AND status='leased' AND lease_owner=?2",
            params![id, owner],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if lease_count != 1 {
        return false;
    }
    if write(&tx).is_err() {
        return false;
    }
    let done = tx
        .execute(
            "UPDATE jobs SET status='done', done_at=?1 WHERE id=?2 AND status='leased' AND lease_owner=?3",
            params![now, id, owner],
        )
        .is_ok_and(|n| n == 1);
    done && tx.commit().is_ok()
}
fn enqueue_job(conn: &Connection, kind: &str, payload: &str) -> i64 {
    conn.execute(
        "INSERT INTO jobs(kind,payload,created) VALUES(?1,?2,?3)",
        params![kind, payload, now()],
    )
    .unwrap_or(0);
    conn.last_insert_rowid()
}

fn cmd_enqueue(args: &[String]) {
    let Some(kind) = args.first() else {
        err_exit("usage: rainbow enqueue <kind> [payload]");
    };
    let conn = open_db();
    let id = enqueue_job(&conn, kind, args.get(1).map_or("", String::as_str));
    println!("queued job {id} ({kind})");
}

/// `rainbow fetch-article <story_id>`: fetch and store one story's full
/// article text through the same guarded path ingest uses (SSRF check,
/// size cap, no sessions, no bypassing refusals). Lets thin feed
/// descriptions be filled on demand instead of waiting for a fresh ingest.
fn cmd_fetch_article(args: &[String]) {
    let Some(id_str) = args.first() else {
        err_exit("usage: rainbow fetch-article <story_id>");
    };
    let Ok(id) = id_str.parse::<i64>() else {
        err_exit("story id must be a number");
    };
    let conn = open_db();
    let Some(story) = get_story(&conn, id) else {
        err_exit(&format!("no story {id}"));
    };
    if has_full_article(&conn, id) {
        println!("story {id} already has a full article");
        return;
    }
    if maybe_fetch_article(&conn, id, &story.url) {
        let len: i64 = conn
            .query_row(
                "SELECT length(body) FROM article_texts WHERE story_id=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        println!("story {id}: stored {len} chars of article text");
    } else {
        let err: String = conn
            .query_row(
                "SELECT COALESCE(error,'') FROM article_texts WHERE story_id=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        err_exit(&format!("story {id}: fetch failed: {err}"));
    }
}

fn cmd_worker(args: &[String]) {
    // `rainbow worker once [owner]`: claim one job and commit it as
    // the owner. `rainbow worker run [owner] [rounds]`: loop until
    // the queue drains or rounds run out, retrying failures.
    let mode = args.first().map_or("once", String::as_str);
    let owner = args.get(1).cloned().unwrap_or_else(|| "worker".to_string());
    match mode {
        "once" => {
            let conn = open_db();
            match run_one_job(&conn, &owner, now()) {
                Some(id) => println!("job {id} processed"),
                None => println!("no jobs"),
            }
        }
        "run" => {
            let rounds: usize = args
                .get(2)
                .and_then(|s| s.parse().ok())
                .filter(|n| *n > 0)
                .unwrap_or(10);
            for _ in 0..rounds {
                let conn = open_db();
                if run_one_job(&conn, &owner, now()).is_none() {
                    println!("no jobs");
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
        other => err_exit(&format!("unknown worker mode: {other} (use once|run)")),
    }
}

fn diary_html(conn: &Connection) -> String {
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("init") => cmd_init(),
        Some("media") => cmd_media(&args[1..]),
        Some("serve") => {
            let bind = args.get(1).map_or_else(
                || std::env::var("RAINBOW_BIND").unwrap_or_else(|_| "127.0.0.1:8181".into()),
                String::clone,
            );
            serve(&bind);
        }
        Some("doctor") => cmd_doctor(),
        Some("health") => cmd_health(),
        Some("validate") => cmd_validate(),
        Some("ingest") => {
            let _ = cmd_ingest(&args[1..]);
        }
        Some("add-source") => cmd_add_source(&args[1..]),
        Some("sources") => cmd_sources(&args[1..]),
        Some("backup") => cmd_backup(&args[1..]),
        Some("restore") => cmd_restore(&args[1..]),
        Some("drill") => cmd_drill(&args[1..]),
        Some("ask") => cmd_ask(&args[1..]),
        Some("eval") => cmd_eval(&args[1..]),
        Some("pair") => cmd_pair(&args[1..]),
        Some("export-data") => cmd_export_data(),
        Some("maintain") => cmd_maintain(&args[1..]),
        Some("scout") => cmd_scout(&args[1..]),
        Some("experiment") => cmd_experiment(&args[1..]),
        Some("browse") => cmd_browse(&args[1..]),
        Some("reindex") => cmd_reindex(&args[1..]),
        Some("bench") => cmd_bench(&args[1..]),
        Some("budget") => cmd_budget(&args[1..]),
        Some("prefer") => cmd_prefer(&args[1..]),
        Some("worth-it") => cmd_worth_it(),
        Some("drift") => cmd_drift(),
        Some("diary") => cmd_diary(&args[1..]),
        Some("learning") => cmd_learning(&args[1..]),
        Some("enqueue") => cmd_enqueue(&args[1..]),
        Some("fetch-article") => cmd_fetch_article(&args[1..]),
        Some("worker") => cmd_worker(&args[1..]),
        Some("ranking") => cmd_ranking(&args[1..]),
        _ => {
            println!(
                "Rainbow 0.1.0 (local v1)\n\nUsage:\n  rainbow init\n  rainbow serve [bind]            # default 127.0.0.1:8181\n  rainbow ingest [url ...]        # RSS/Atom/JSON Feed, SSRF-guarded\n  rainbow add-source <name> <url> [topic]\n  rainbow sources install|list|export|import <file>\n  rainbow ask <question>          # extractive, cited\n  rainbow fetch-article <id>       # full text for one story (guarded)\n  rainbow doctor | validate | backup [path] | restore <path>"
            );
        }
    }
}

// G19: the inline test module moved to src/tests/*, one file per area.
#[cfg(test)]
#[path = "tests/auth.rs"]
mod tests_auth;
#[cfg(test)]
#[path = "tests/common.rs"]
mod tests_common;
#[cfg(test)]
#[path = "tests/ingest.rs"]
mod tests_ingest;
#[cfg(test)]
#[path = "tests/jobs.rs"]
mod tests_jobs;
#[cfg(test)]
#[path = "tests/media.rs"]
mod tests_media;
#[cfg(test)]
#[path = "tests/misc.rs"]
mod tests_misc;
#[cfg(test)]
#[path = "tests/render.rs"]
mod tests_render;
#[cfg(test)]
#[path = "tests/router.rs"]
mod tests_router;
