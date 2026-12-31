//! Rainbow CLI: init, serve, ingest, doctor, backup, restore, ask.
//! Working v1 (local release profile): std-only HTTP server, rusqlite store,
//! RSS/Atom/JSON-Feed ingest with SSRF guard, deterministic sealed feed,
//! Reading + Index layouts, System/Light/Dark, search, saved, Why,
//! extractive Ask/Research, browser read-aloud. No model required.
use rainbow_config::{
    config_value, ingest_limits_from, parse_config, redact_secret, scheduler_config,
    ui_defaults_from,
};
use rainbow_core::{
    Figure, Story, canonical_compare_key, content_keywords, esc, esc_md, fnv, keywords, plain_text,
    title_tokens,
};
use rainbow_enrich::{enrich_figures, extract_figures, figures_from};
use rainbow_extract::{extract_article, is_comments_placeholder, strip_submitted_by_lead_in};
use rainbow_fetch::{
    FetchError, FetchOutcome, check_url, fetch_conditional, fetch_url, robots::robots_allows,
};
use rainbow_intel::{build_report, compare_reports, detect_trends};
use rainbow_llm::{
    chat_completion, effective_strategy, endpoint_host_port, is_local_endpoint, prompt_for,
    provider_available, provider_for, providers_from_config, strategy_for,
};
use rainbow_store::{bound_story_revisions, insert_story, migrate};
mod auth;
mod ingest;
mod jobs;
mod media;
mod proxy;
mod render;
mod router;
mod visit;
use visit::{
    active_visit, anchor_page, changed_since_read, ensure_visit, mark_read, mark_seen, read_map,
    unseen_stories, visit_head_ids, visit_page_ids, visit_since,
};
#[cfg(test)]
use visit::{input_fingerprint, start_visit, unseen_ids};

use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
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

/// G19: presentation seam re-exported so router and tests keep
/// resolving these names from the crate root.
pub(crate) use render::{
    card_inner, is_linkable_url, layout_script, open_original_button, page, pager_html, paragraphs,
    relative_time, render_catchup, render_feed_cards, safe_snippet, topic_feed_html, topic_tiles,
    unix_day_local,
};

/// G19: jobs seam re-exported so the rest of the crate keeps
/// resolving these names from the crate root.
pub(crate) use jobs::{
    enqueue_cluster_judgments, enqueue_head_comparisons, enqueue_head_summaries, enqueue_job,
    enqueue_research, enqueue_saved_summaries, enqueue_thin_article_fetches,
    enqueue_visible_summaries, enqueue_visit_comparisons, prune_finished_jobs, requeue_leases,
    run_one_job, spawn_job_worker,
};

/// G19: media seam re-exported so the rest of the crate keeps
/// resolving these names from the crate root.
pub(crate) use media::{assets_html, cmd_media, media_content_type, safe_asset_rel};

/// G19: auth seam re-exported so the rest of the crate keeps
/// resolving these names from the crate root.
pub(crate) use auth::{
    cmd_pair, consume_pairing, issue_session, pair_page_html, pairing_valid, session_token_from,
    sha256_hex, window_rate_allowed,
};

/// G19: ingest seam re-exported so the rest of the crate keeps
/// resolving these names from the crate root.
pub(crate) use ingest::{cmd_browse, cmd_ingest};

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

/// H1: last feed anomaly per source (items sharing a link, items
/// without one), cleared on the next clean fetch. Shown on /sources and
/// in `rainbow health`.
fn record_feed_note(conn: &Connection, url: &str, note: &str) {
    let _ = conn.execute(
        "UPDATE sources SET note=?1 WHERE url=?2",
        params![note, url],
    );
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
// Input validation for /api/ask, not a ranking threshold: real questions
// are short, but the 1 MB body cap allows ~140k words, and the extractive
// term scan burns ~6 s of CPU per such request (measured 2026-12-31).
// Overlong questions are refused with a 400 instead.
const MAX_QUESTION_CHARS: usize = 2000;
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
    let limit = task_daily_limit(entries, "figures");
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
            // F11: a period that is part of an abbreviation (month,
            // initial, title, "e.g.", "No. 5") is not a sentence end;
            // splitting there left dangling fragments ("Jan.") that the
            // grounding guard then dropped.
            if ends && !(c == '.' && abbreviation_period(&chars, idx)) {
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

/// F11: is the period at `idx` part of an abbreviation rather than a
/// sentence terminator? True for initials (single letters), a small
/// title/month/abbreviation list, and a following digit ("No. 5",
/// "Jan. 24"). The word before the period is the alnum run ending at it.
fn abbreviation_period(chars: &[(usize, char)], idx: usize) -> bool {
    const ABBREV: [&str; 16] = [
        "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "oct", "nov", "dec", "mr", "mrs",
        "ms", "dr", "etc",
    ];
    let mut word = String::new();
    let mut i = idx;
    while i > 0 && chars[i - 1].1.is_alphanumeric() {
        word.insert(0, chars[i - 1].1);
        i -= 1;
    }
    if word.chars().count() <= 1 {
        return true; // initials: "J.", "U.S."
    }
    if ABBREV.contains(&word.to_ascii_lowercase().as_str()) {
        return true;
    }
    // "No. 5", "Art. 12": a digit follows the space after the period.
    let mut j = idx + 1;
    while j < chars.len() && chars[j].1.is_whitespace() {
        j += 1;
    }
    j < chars.len() && chars[j].1.is_ascii_digit()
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

/// Sentence-level citations (docs/proposals-sentence-citations): one
/// validated passage per displayed sentence, in order. Extractive gists
/// and comparison lines are exact by construction: sentence i is the
/// passage at citation i, so each entry binds to its own index.
fn extractive_sentence_citations(sentences: &[String]) -> String {
    let arr: Vec<Value> = sentences
        .iter()
        .enumerate()
        .map(|(i, s)| json!({"sentence": s, "citation_ids": [i]}))
        .collect();
    serde_json::to_string(&arr).unwrap_or_else(|_| "[]".to_string())
}

/// Model-written sentences bind only when the support is unambiguous: a
/// verbatim quoted span, a shared number run, or at least two shared
/// content terms. Anything weaker is honest absence (empty
/// `citation_ids`), never a guess. The grounding guard is unchanged;
/// this only links kept sentences to the row's existing passages.
fn model_sentence_citations(sentences: &[String], cites: &[EvidencePassage]) -> String {
    let arr: Vec<Value> = sentences
        .iter()
        .map(|s| {
            json!({
                "sentence": s,
                "citation_ids": bind_sentence_citations(s, cites),
            })
        })
        .collect();
    serde_json::to_string(&arr).unwrap_or_else(|_| "[]".to_string())
}

fn bind_sentence_citations(sentence: &str, cites: &[EvidencePassage]) -> Vec<usize> {
    let s = fold_typographic(sentence);
    let s_low = s.to_lowercase();
    let mut terms = content_keywords(&s_low);
    terms.sort();
    terms.dedup();
    let numbers = digit_runs(&s_low);
    let quotes = quoted_spans(&s_low);
    let mut out = Vec::new();
    for (i, c) in cites.iter().enumerate() {
        let e = fold_typographic(&c.excerpt).to_lowercase();
        let bound = quotes.iter().any(|q| e.contains(q.as_str()))
            || numbers.iter().any(|n| e.contains(n.as_str()))
            || terms.iter().filter(|t| e.contains(t.as_str())).count() >= 2;
        if bound {
            out.push(i);
        }
    }
    out
}

/// Maximal runs of ASCII digits of two or more characters. Single
/// digits ("7", "2") carry no signal and are excluded.
fn digit_runs(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if cur.len() >= 2 {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.clear();
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

/// Verbatim spans between double quote marks (typographic quotes are
/// folded first), four or more characters long. Single quotes are not
/// scanned: apostrophes would create false spans.
fn quoted_spans(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        match after.find('"') {
            Some(end) => {
                let span = &after[..end];
                if span.chars().count() >= 4 {
                    out.push(span.to_string());
                }
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    out
}

/// S02: produce the gist for a story, pinned to its current revision. The
/// model path keeps only guard-passing sentences; any failure falls back to
/// the validated extractive passages. None means nothing grounded exists.
/// The fifth element is sentence-level citations (see
/// docs/proposals-sentence-citations): a JSON array parallel to the
/// displayed sentences, each binding a sentence to indices of the
/// aggregate citations; model sentences bind only on unambiguous
/// support.
/// F2: typographic folding for grounding. The store carries curly
/// apostrophes and quotes; the model often writes straight ones (and
/// vice versa). Folding both sides before comparison keeps good entries
/// from being rejected — every strict-checker flag in the 2026-12-30
/// timeline eval was an apostrophe variant, never a real hallucination.
fn fold_typographic(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201E}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            '\u{2026}' => '.',
            c => c,
        })
        .collect()
}

const MONTH_PREFIXES: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// F2: ground one model timeline entry against the stored text. Every
/// year/number (2+ digit runs, equal as runs), month and proper noun
/// (4+ chars, capitalised) in the entry must appear in the body after
/// typographic folding; an entry with nothing checkable is rejected.
/// This is the verbatim guard the eval contract promises: model text is
/// never shown unless every date, number and name in it is in the text.
fn timeline_entry_grounded(entry: &str, body: &str) -> bool {
    let e = fold_typographic(entry);
    let b = fold_typographic(body);
    let b_low = b.to_lowercase();
    // Digit runs in the body, for run-equality number checks.
    let mut b_runs: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in b.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            b_runs.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        b_runs.push(cur);
    }
    // Alphabetic words in the body, for month-prefix checks.
    let b_words: Vec<String> = b
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut checked = 0;
    for word in e.split_whitespace() {
        let core: String = word
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '\'')
            .collect();
        if core.is_empty() {
            continue;
        }
        // Number: any 2+ digit run inside the word must equal a body run.
        let mut run = String::new();
        let mut has_number = false;
        for c in core.chars() {
            if c.is_ascii_digit() {
                run.push(c);
            } else if !run.is_empty() {
                has_number = true;
                if run.len() >= 2 && !b_runs.iter().any(|r| r == &run) {
                    return false;
                }
                run.clear();
            }
        }
        if !run.is_empty() {
            has_number = true;
            if run.len() >= 2 && !b_runs.iter().any(|r| r == &run) {
                return false;
            }
        }
        let mut is_month = false;
        if core.len() >= 3 && core.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
            let prefix = core[..3.min(core.len())].to_ascii_lowercase();
            if MONTH_PREFIXES.contains(&prefix.as_str())
                && core.len() <= 9
                && b_words.iter().any(|w| w.starts_with(&prefix))
            {
                is_month = true;
                checked += 1;
            }
        }
        if !is_month
            && !has_number
            && core.len() >= 4
            && core.chars().next().is_some_and(char::is_uppercase)
        {
            // Proper noun: folded, case-insensitive substring.
            if !b_low.contains(&core.to_lowercase()) {
                return false;
            }
            checked += 1;
        }
        if has_number {
            checked += 1;
        }
    }
    checked > 0
}

/// F2: parse a summary@2 reply. `INSUFFICIENT` or anything unparseable
/// is None, so the caller falls back to the extractive gist. A JSON
/// `{summary, timeline}` yields the summary text (for the existing
/// sentence guard) and the grounded timeline: entries are checked one by
/// one and ungrounded ones dropped, capped at 5; `NONE` or a missing
/// timeline is an empty vec (the story gets no timeline).
fn parse_summary_reply(reply: &str, body: &str) -> Option<(String, Vec<String>)> {
    let trimmed = reply.trim();
    if trimmed == "INSUFFICIENT" {
        return None;
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    let v: Value = serde_json::from_str(&trimmed[start..=end]).ok()?;
    let summary = v.get("summary")?.as_str()?.trim().to_string();
    if summary.is_empty() {
        return None;
    }
    let mut timeline = Vec::new();
    if let Some(arr) = v.get("timeline").and_then(|t| t.as_array()) {
        for entry in arr {
            if timeline.len() >= 5 {
                break;
            }
            if let Some(e) = entry.as_str() {
                let e = e.trim();
                if !e.is_empty() && timeline_entry_grounded(e, body) {
                    timeline.push(e.to_string());
                }
            }
        }
    }
    Some((summary, timeline))
}

fn generate_summary(
    conn: &Connection,
    s: &Story,
) -> Option<(String, String, String, Vec<String>, String)> {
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
            // F2: summary@2 replies are JSON {summary, timeline}; the
            // timeline arrives already grounded entry by entry. An
            // unparseable reply falls through to the extractive gist.
            && let Some((summary, timeline)) = parse_summary_reply(&reply, &body)
        {
            let kept = guard_summary_sentences(&summary, &body);
            if !kept.is_empty() {
                return Some((
                    kept.join(" "),
                    pr.model.clone(),
                    citations_json(&cites),
                    timeline,
                    model_sentence_citations(&kept, &cites),
                ));
            }
        }
    }
    if passage_gist.is_empty() {
        return None;
    }
    let gist_sentences: Vec<String> = cites.iter().map(|c| c.excerpt.clone()).collect();
    Some((
        passage_gist,
        "extractive".to_string(),
        citations_json(&cites),
        Vec::new(),
        extractive_sentence_citations(&gist_sentences),
    ))
}

#[allow(clippy::too_many_arguments)]
fn write_summary(
    conn: &Connection,
    story_id: i64,
    revision: i64,
    body: &str,
    model: &str,
    citations: &str,
    timeline: &[String],
    sentence_citations: &str,
) -> Result<(), String> {
    let timeline_json = serde_json::to_string(timeline).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "INSERT INTO story_summaries(story_id,revision,body,model,citations,timeline,sentence_citations,created) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(story_id) DO UPDATE SET revision=excluded.revision,body=excluded.body,model=excluded.model,citations=excluded.citations,timeline=excluded.timeline,sentence_citations=excluded.sentence_citations,created=excluded.created",
        params![story_id, revision, body, model, citations, timeline_json, sentence_citations, now()],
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
    let _ = write_summary(conn, story_id, revision, body, model, citations, &[], "[]");
}

/// The gist for a story at its current revision, or None when stale (a
/// correction bumped the revision) or never generated.
fn summary_for(conn: &Connection, story_id: i64, revision: i64) -> Option<Value> {
    conn.query_row(
        "SELECT revision,body,model,citations,timeline FROM story_summaries WHERE story_id=?1 AND revision=?2",
        params![story_id, revision],
        |r| {
            Ok(json!({
                "revision": r.get::<_, i64>(0)?,
                "body": r.get::<_, String>(1)?,
                "model": r.get::<_, String>(2)?,
                "citations": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or_else(|_| Value::Array(Vec::new())),
                "timeline": serde_json::from_str::<Value>(&r.get::<_, String>(4).unwrap_or_else(|_| "[]".to_string())).unwrap_or_else(|_| Value::Array(Vec::new())),
            }))
        },
    )
    .ok()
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
/// exists (single source, thin texts, or no validated passages). The
/// fourth element is sentence-level citations (see
/// docs/proposals-sentence-citations): one binding per displayed line;
/// extractive lines bind to their own passage, model lines only on
/// unambiguous support.
fn generate_comparison(conn: &Connection, s: &Story) -> Option<(String, String, String, String)> {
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
    let mut line_texts: Vec<String> = Vec::new();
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
        line_texts.push(format!("{source}: {sent}"));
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
                return Some((
                    kept.join("\n"),
                    pr.model.clone(),
                    citations_json(&cites),
                    model_sentence_citations(&kept, &cites),
                ));
            }
        }
    }
    Some((
        extractive_body,
        "extractive".to_string(),
        citations_json(&cites),
        extractive_sentence_citations(&line_texts),
    ))
}

fn write_comparison(
    conn: &Connection,
    story_id: i64,
    revision: i64,
    body: &str,
    model: &str,
    citations: &str,
    sentence_citations: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO story_comparisons(story_id,revision,body,model,citations,sentence_citations,created) VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(story_id) DO UPDATE SET revision=excluded.revision,body=excluded.body,model=excluded.model,citations=excluded.citations,sentence_citations=excluded.sentence_citations,created=excluded.created",
        params![story_id, revision, body, model, citations, sentence_citations, now()],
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
    let _ = write_comparison(conn, story_id, revision, body, model, citations, "[]");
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
    .filter(|v| !comparison_stale(conn, &v["citations"]))
}

/// F10: a stored comparison is grounded only while every cited member
/// still says what the citation quoted. When a cited story is revised
/// (a correction, or a later article fetch overwriting the body) the
/// offsets can no longer be re-verified from the store, so the comparison
/// is stale and must not render (grounded or absent). The scheduler
/// sweep drops stale rows so the story re-qualifies for a fresh
/// comparison; the read path never mutates.
fn comparison_stale(conn: &Connection, citations: &Value) -> bool {
    let Some(arr) = citations.as_array() else {
        return false;
    };
    for c in arr {
        let Some(sid) = c["story_id"].as_i64() else {
            return true;
        };
        let Some(crev) = c["revision"].as_i64() else {
            return true;
        };
        let Some(excerpt) = c["excerpt"].as_str() else {
            return true;
        };
        let (Some(start), Some(end)) = (c["start"].as_u64(), c["end"].as_u64()) else {
            return true;
        };
        let Ok(start) = usize::try_from(start) else {
            return true;
        };
        let Ok(end) = usize::try_from(end) else {
            return true;
        };
        let Some(story) = get_story(conn, sid) else {
            return true; // cited story pruned or gone
        };
        if story.revision != crev {
            return true;
        }
        let ev = EvidencePassage {
            story_id: sid,
            revision: crev,
            start,
            end,
            excerpt: excerpt.to_string(),
        };
        if !validate_evidence(&display_body(conn, &story), &ev) {
            return true;
        }
    }
    false
}

/// F10: drop stored comparisons whose cited evidence no longer verifies,
/// so `enqueue_visit_comparisons` can re-queue them on the same tick.
/// Bounded by the table size; runs once per scheduler tick.
fn sweep_stale_comparisons(conn: &Connection) -> i64 {
    let mut rows: Vec<(i64, String)> = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT story_id,citations FROM story_comparisons")
        && let Ok(m) = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
    {
        rows = m.filter_map(Result::ok).collect();
    }
    let mut dropped = 0;
    for (sid, cj) in rows {
        let v: Value = serde_json::from_str(&cj).unwrap_or(Value::Array(Vec::new()));
        if comparison_stale(conn, &v) {
            let _ = conn.execute("DELETE FROM story_comparisons WHERE story_id=?1", [sid]);
            dropped += 1;
        }
    }
    dropped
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
    let independent_urls: HashSet<String> = all
        .iter()
        .filter(|s| s.independent == 1)
        .map(|s| canonical_compare_key(&s.url))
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
        // H9: same_partners keys are canonical; look up and compare
        // against the canonical story URL.
        let sk_url = canonical_compare_key(&sk.url);
        let model_hit = same_partners.get(sk_url.as_str()).is_some_and(|others| {
            others
                .iter()
                .any(|u| *u != sk_url && independent_urls.contains(*u))
        });
        if token_hit || model_hit {
            out.insert(id);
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

/// T08: conservative event matching. Titles must share at least three
/// meaningful words and a 0.6 Jaccard overlap, from different sources.
/// Ambiguous pairs stay separate rather than merging guesses together.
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
    // H9: the cached set is canonical, so look it up canonically; the
    // story's own key is computed once, not per candidate.
    //
    // Candidate discovery uses the persistent title-token index instead
    // of walking every stored story: the token rule needs >= 3 shared
    // title tokens, so a story sharing fewer cannot qualify (the GROUP
    // BY below is a proven superset of the rule's matches), and
    // model-judged pairs come from the judgment table. The full-store
    // scan cost ~10 ms per story-page request at 2.3k stories (bench,
    // 2026-12-31); the index makes the read proportional to the
    // candidates. The exact rule still decides, and the result order
    // (significance, published, id DESC) and the take(10) bound are
    // unchanged.
    let s_canon = canonical_compare_key(&s.url);
    let mut candidate_ids: HashSet<i64> = HashSet::new();
    let tokens = title_tokens(&s.title);
    if tokens.len() >= 3 {
        let placeholders: Vec<String> = (0..tokens.len()).map(|i| format!("?{}", i + 1)).collect();
        let sql = format!(
            "SELECT story_id FROM story_tokens WHERE token IN ({}) GROUP BY story_id HAVING COUNT(*) >= 3",
            placeholders.join(",")
        );
        if let Ok(mut st) = conn.prepare(&sql)
            && let Ok(rows) = st.query_map(rusqlite::params_from_iter(tokens.iter()), |r| {
                r.get::<_, i64>(0)
            })
        {
            for id in rows.flatten() {
                candidate_ids.insert(id);
            }
        }
    }
    // Model-judged pairs: a judgment may relate s to a story whose title
    // shares fewer than 3 tokens (that is partly why the model judged
    // it), so partner URLs are resolved separately.
    let mut partner_urls: Vec<String> = Vec::new();
    for key in same {
        if let Some((a, b)) = key.split_once('|') {
            if a == s_canon {
                partner_urls.push(b.to_string());
            } else if b == s_canon {
                partner_urls.push(a.to_string());
            }
        }
    }
    if !partner_urls.is_empty() {
        // Exact URLs match directly; variant URLs need the canonical key
        // of every stored URL, so that map is built only when a judgment
        // actually involves this story (URL-only scan, no tokenization).
        if let Ok(mut st) = conn.prepare("SELECT id, url FROM stories")
            && let Ok(rows) =
                st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        {
            for (id, url) in rows.flatten() {
                if partner_urls
                    .iter()
                    .any(|p| *p == canonical_compare_key(&url))
                {
                    candidate_ids.insert(id);
                }
            }
        }
    }
    let mut out: Vec<Story> = Vec::new();
    for id in candidate_ids {
        if id == s.id {
            continue;
        }
        if let Some(o) = get_story(conn, id)
            && (same_event(s, &o)
                || same.contains(&cluster_key(&s_canon, &canonical_compare_key(&o.url))))
        {
            out.push(o);
        }
    }
    out.sort_by(|a, b| {
        b.significance
            .cmp(&a.significance)
            .then(b.published.cmp(&a.published))
            .then(b.id.cmp(&a.id))
    });
    out.truncate(10);
    out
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
    // H9: canonical-equal groups are resolved by canonical preference
    // (the clean twin leads the feed even when a variant out-ranks it,
    // which the `id DESC` tie-break otherwise does), then by rank order.
    // Each story's canonical key is computed once and reused below.
    let canons: Vec<String> = keys.iter().map(|k| canonical_compare_key(&k.url)).collect();
    let mut groups: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, c) in canons.iter().enumerate() {
        groups.entry(c.as_str()).or_default().push(i);
    }
    let mut pre_hidden: HashSet<i64> = HashSet::new();
    for members in groups.values() {
        if members.len() < 2 {
            continue;
        }
        let keeper = members
            .iter()
            .copied()
            .find(|&i| keys[i].url == canons[i])
            .unwrap_or(members[0]);
        for &i in members {
            if i != keeper {
                pre_hidden.insert(keys[i].id);
            }
        }
    }
    let mut token_index: HashMap<String, Vec<usize>> = HashMap::new();
    let mut kept_urls: HashSet<String> = HashSet::new();
    let mut out: Vec<Story> = Vec::new();
    let mut stories = stories.into_iter();
    for (i, k) in keys.iter().enumerate() {
        let Some(s) = stories.next() else { break };
        if pre_hidden.contains(&s.id) {
            continue;
        }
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
            .get(canons[i].as_str())
            .is_some_and(|others| others.iter().any(|u| kept_urls.contains(*u)));
        if !token_dup && !model_dup {
            out.push(s);
            // H9: kept set is canonical, so a variant row is hidden
            // behind its canonical twin on the read path.
            kept_urls.insert(canons[i].clone());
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

/// H2: a component larger than this is never closed (guard against
/// pathological chains and the O(n^2) pair explosion inside one
/// component). Never bites on live data today; largest eligible
/// component is 3. Evaluated in docs/eval-cluster-closure-2026-12-30.md.
const CLOSURE_MAX_COMPONENT: usize = 8;

/// Union-find root with path-style lookup (no compression; tables are
/// bounded by the daily cluster budget, so chains stay short).
fn find_root(parent: &mut HashMap<String, String>, x: &str) -> String {
    parent.entry(x.to_string()).or_insert_with(|| x.to_string());
    let mut cur = x.to_string();
    while parent[&cur] != cur {
        cur = parent[&cur].clone();
    }
    cur
}

/// Every cached "same" pair, closed transitively, for render-time use
/// without per-pair queries. Pairwise verdicts are not transitive on
/// their own (A-B and B-C same left C unmerged with A), so each
/// connected component of the SAME graph is joined into all internal
/// pairs — but only when the component is trustworthy: no internal pair
/// carries an explicit "different" verdict (which the merge would
/// contradict) and the component has at most `CLOSURE_MAX_COMPONENT`
/// members. Ineligible components keep the direct verdicts only, so an
/// unreachable model or a torn cluster degrades to today's behaviour.
/// The table is bounded by the daily cluster budget, so loading and
/// closing it is cheap. Evaluated in
/// docs/eval-cluster-closure-2026-12-30.md.
fn model_same_set(conn: &Connection) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut different: HashSet<String> = HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT key, verdict FROM cluster_judgments")
        && let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
    {
        for (key, verdict) in rows.flatten() {
            // H9: canonicalize pair keys at load so a verdict stored
            // under a variant URL matches the canonical pair; writes
            // keep storing the exact URLs, so no migration is needed.
            let canon = match key.split_once('|') {
                Some((a, b)) => cluster_key(&canonical_compare_key(a), &canonical_compare_key(b)),
                None => key,
            };
            if verdict == 1 {
                out.insert(canon);
            } else {
                different.insert(canon);
            }
        }
    }
    let mut parent: HashMap<String, String> = HashMap::new();
    for key in &out {
        if let Some((a, b)) = key.split_once('|') {
            let (ra, rb) = (find_root(&mut parent, a), find_root(&mut parent, b));
            if ra != rb {
                parent.insert(ra, rb);
            }
        }
    }
    // Collect members only after every union, so no component is split
    // across stale roots.
    let mut members: HashMap<String, HashSet<String>> = HashMap::new();
    for key in &out {
        if let Some((a, b)) = key.split_once('|') {
            let root = find_root(&mut parent, a);
            let entry = members.entry(root).or_default();
            entry.insert(a.to_string());
            entry.insert(b.to_string());
        }
    }
    for set in members.values() {
        let mut urls: Vec<&str> = set.iter().map(String::as_str).collect();
        if urls.len() > CLOSURE_MAX_COMPONENT {
            continue;
        }
        urls.sort_unstable();
        let eligible = urls.iter().enumerate().all(|(i, a)| {
            urls[i + 1..]
                .iter()
                .all(|b| !different.contains(&cluster_key(a, b)))
        });
        if eligible {
            for (i, a) in urls.iter().enumerate() {
                for b in &urls[i + 1..] {
                    out.insert(cluster_key(a, b));
                }
            }
        }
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

/// Bounded recovery pool for cluster pairs whose job failed on an earlier
/// day (see `cluster_retry_pairs`).
const CLUSTER_RETRY_PAIR_CAP: usize = 30;

/// Loose-floor candidate pairs for the model pass. Different sources, each
/// title >= 3 meaningful tokens (as `same_event` and the eval require),
/// shared >= 2, the rule did not merge, not already judged, and no active or
/// same-day-failed job (a just-failed pair is left alone until the daily
/// budget refreshes, so it does not churn every tick).
/// Ranked by overlap then recency; the scan is bounded to the top
/// `scan` ranked stories of the last 30 days (the feed's first page is
/// where duplicates hurt most), so one tick cannot blow up. Failed pairs
/// from earlier days get one more bounded look via `cluster_retry_pairs`.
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
    let mut res: Vec<(i64, i64)> = out
        .into_iter()
        .take(cap)
        .map(|(_, _, a, b)| (a, b))
        .collect();
    // Recovery for failed batches: pairs whose cluster job failed before
    // today are offered again (below the ranked picks) while both stories
    // are still fresh, so one model outage does not abandon them once the
    // ranking window moves on.
    for pair in cluster_retry_pairs(conn, since, day_start, &judged, &pending, &res) {
        if res.len() >= cap {
            break;
        }
        res.push(pair);
    }
    res
}

/// Pairs whose cluster job failed on an earlier day stay worth judging while
/// both stories are fresh, even if the ranking window (the top `scan` stories
/// of `cluster_candidates`) has moved on since: an outage used to burn the
/// attempts and then abandon the pair for good once the stories slid out of
/// the window. Same eligibility rules as the scan, bounded by
/// `CLUSTER_RETRY_PAIR_CAP`, and the ranked picks (already in `taken`) win
/// any overlap.
fn cluster_retry_pairs(
    conn: &Connection,
    since: i64,
    day_start: i64,
    judged: &HashSet<String>,
    pending: &HashSet<String>,
    taken: &[(i64, i64)],
) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::new();
    let mut seen: HashSet<(i64, i64)> = taken.iter().map(|(a, b)| (*a.min(b), *a.max(b))).collect();
    let Ok(mut st) = conn.prepare(
        "SELECT payload FROM jobs WHERE kind='cluster' AND status='failed' AND created<?1 ORDER BY id DESC",
    ) else {
        return out;
    };
    let Ok(rows) = st.query_map([day_start], |r| r.get::<_, String>(0)) else {
        return out;
    };
    for payload in rows.filter_map(Result::ok) {
        if out.len() >= CLUSTER_RETRY_PAIR_CAP {
            break;
        }
        let Some((au, bu)) = payload.split_once('|') else {
            continue;
        };
        let (Some(a), Some(b)) = (story_by_url(conn, au), story_by_url(conn, bu)) else {
            continue;
        };
        if a.published < since || b.published < since {
            continue;
        }
        let pair = (a.id.min(b.id), a.id.max(b.id));
        if seen.contains(&pair) {
            continue;
        }
        let key = cluster_key(&a.url, &b.url);
        if judged.contains(&key) || pending.contains(&key) {
            continue;
        }
        let (ta, tb) = (title_tokens(&a.title), title_tokens(&b.title));
        if ta.len() < 3 || tb.len() < 3 || a.source == b.source || same_event(&a, &b) {
            continue;
        }
        let set: HashSet<&String> = ta.iter().collect();
        if tb.iter().filter(|t| set.contains(*t)).count() < 2 {
            continue;
        }
        seen.insert(pair);
        out.push((a.id, b.id));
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

/// F5: earlier stored stories that give background for this one. Same
/// topic, published before it, different source, significance > 0, and
/// neither a duplicate nor a related version (not `same_event`, not in
/// the same model cluster). Ranked by meaningful keyword overlap (title
/// content terms against the candidate's title+summary), then by
/// significance; at most 3. Deterministic: no model call, no ranking
/// change, nothing invented — every line links to a stored story.
fn background_for(conn: &Connection, s: &Story, same: &HashSet<String>) -> Vec<Story> {
    let terms = content_keywords(&s.title);
    if terms.is_empty() {
        return Vec::new();
    }
    let s_canon = canonical_compare_key(&s.url);
    // Candidates that could become background: same topic, older,
    // significant, different source. The filter lives in SQL now —
    // walking every stored story per request cost ~17 ms at 5k stories
    // on the story-page read path. idx_stories_topic(topic, published
    // DESC) covers filter and order, and the cap bounds the string
    // matching even inside a busy topic; background ranks by title
    // overlap, and an older same-topic story almost never wins, so the
    // cap changes no realistic result.
    let Ok(mut st) = conn.prepare(
        "SELECT id,url,title,summary,source,topic,lang,published,significance,independent,revision,corrected \
         FROM stories WHERE topic=?1 AND significance>0 AND published<?2 AND source<>?3 \
         ORDER BY published DESC, id DESC LIMIT 500",
    ) else {
        return Vec::new();
    };
    let mut scored: Vec<(usize, i64, Story)> = Vec::new();
    let rows = st.query_map(params![s.topic, s.published, s.source], |r| {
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
    });
    for o in rows.map_or_default(|it| it.filter_map(Result::ok).collect::<Vec<_>>()) {
        if same_event(s, &o)
            || same.contains(&cluster_key(&s_canon, &canonical_compare_key(&o.url)))
        {
            continue;
        }
        let hay = format!("{} {}", o.title, o.summary).to_lowercase();
        let hits = terms.iter().filter(|t| hay.contains(t.as_str())).count();
        if hits == 0 {
            continue;
        }
        scored.push((hits, o.significance, o));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    scored.into_iter().take(3).map(|(_, _, o)| o).collect()
}

/// F5: the compact "Background from your feed" section. Renders when at
/// least two background stories exist (one link is a footnote, not a
/// section); otherwise nothing.
fn background_html(conn: &Connection, s: &Story, same: &HashSet<String>) -> String {
    use std::fmt::Write as _;
    let bg = background_for(conn, s, same);
    if bg.len() < 2 {
        return String::new();
    }
    let mut items = String::new();
    for o in &bg {
        let _ = write!(
            items,
            "<li><a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a><span class=\"src\">{source} · {ago}</span></li>",
            id = o.id,
            title = esc(&o.title),
            source = esc(&o.source),
            ago = relative_time(o.published, now())
        );
    }
    format!(
        "<section class=\"panel background\"><h2>Background from your feed</h2><ul class=\"others\">{items}</ul></section>"
    )
}

/// S02: the "The gist" panel — a grounded generated summary; the quiet
/// line and small disclosure (F3) keep the grounding signal, citations
/// stay stored for audit. Empty when the story's current revision has no
/// gist (never fabricate, never promise).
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
        "<section class=\"panel gist\"><h2>The gist {badge}</h2>{timeline_html}<p class=\"gist-body\">{body}</p>{cites_html}</section>",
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

/// F6: a quoted span found verbatim in the stored text, with its exact
/// byte offsets so every quote stays verifiable (`validate_evidence`
/// re-checks them). Nothing is invented: the span is the text between
/// the quote marks, copied as-is.
fn extract_quotes(body: &str, exclude: &str, story_id: i64, revision: i64) -> Vec<EvidencePassage> {
    let chars: Vec<char> = body.chars().collect();
    let byte_at: Vec<usize> = body.char_indices().map(|(i, _)| i).collect();
    let exclude_low = exclude.to_lowercase();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<EvidencePassage> = Vec::new();
    let mut i = 0;
    while i < chars.len() && out.len() < 3 {
        if chars[i] != '"' && chars[i] != '\u{201c}' {
            i += 1;
            continue;
        }
        let open = i;
        let mut j = i + 1;
        while j < chars.len() && chars[j] != '"' && chars[j] != '\u{201d}' {
            j += 1;
        }
        i = j + 1;
        if j >= chars.len() {
            break; // unclosed quote: not a quote span
        }
        let inner: String = chars[open + 1..j].iter().collect();
        let text = inner.trim();
        let clen = text.chars().count();
        // 40-220 chars inclusive: a quote should be a sentence, not a
        // headline or a paragraph dump.
        if !(40..=220).contains(&clen) {
            continue;
        }
        let low = text.to_lowercase();
        // Boilerplate and HTML/URL residue are not quotes worth showing.
        if low.contains("http") || low.contains('<') || low.contains('>') || low.contains('&') {
            continue;
        }
        let alpha = text.chars().filter(|c| c.is_alphabetic()).count();
        if alpha * 5 < clen {
            continue;
        }
        if !seen.insert(low.clone()) {
            continue;
        }
        // Skip what the gist already says; the panel is for new evidence.
        if !exclude_low.is_empty() && exclude_low.contains(&low) {
            continue;
        }
        let start = byte_at[open + 1];
        let end = if j < chars.len() {
            byte_at[j]
        } else {
            body.len()
        };
        out.push(EvidencePassage {
            story_id,
            revision,
            start,
            end,
            excerpt: inner.clone(),
        });
    }
    out
}

/// F6: the stored-text quotes for a story, extracted once per request
/// so the page and the API payload agree.
fn quotes_for(conn: &Connection, s: &Story) -> Vec<EvidencePassage> {
    let body = display_body(conn, s);
    let exclude = summary_for(conn, s.id, s.revision)
        .and_then(|sum| sum["body"].as_str().map(str::to_string))
        .unwrap_or_default();
    extract_quotes(&body, &exclude, s.id, s.revision)
}

/// F6: the compact "Quotes" block. Renders only when the stored text
/// carries strong verbatim quotes; attribution is the source name. The
/// offsets travel in the API payload so a client can re-verify each
/// quote against the stored text.
fn quotes_html_for(quotes: &[EvidencePassage], source: &str) -> String {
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

// ---- HTML ----
/// F14: "What changed" — deterministic sentence-level diff between the
/// body the reader last saw (the revision recorded in `reads`) and the
/// current stored body. Every line is verbatim stored text; no model.
/// None when the reader never read it, read the current revision, the
/// prior snapshot is gone, or nothing differs.
fn what_changed(conn: &Connection, s: &Story) -> Option<(i64, Vec<String>, Vec<String>)> {
    let seen_rev: i64 = conn
        .query_row(
            "SELECT revision FROM reads WHERE story_id=?1",
            [s.id],
            |r| r.get(0),
        )
        .ok()
        .filter(|r| *r < s.revision)?;
    let prior_body: String = conn
        .query_row(
            "SELECT body FROM story_revisions WHERE story_id=?1 AND revision=?2",
            params![s.id, seen_rev],
            |r| r.get(0),
        )
        .ok()?;
    let norm = |x: &str| x.trim().to_string();
    let cur: Vec<String> = split_sentences(&readable_body(&s.body, &s.title))
        .iter()
        .map(|x| norm(x))
        .collect();
    let prior: Vec<String> = split_sentences(&readable_body(&prior_body, &s.title))
        .iter()
        .map(|x| norm(x))
        .collect();
    let prior_set: HashSet<&String> = prior.iter().collect();
    let cur_set: HashSet<&String> = cur.iter().collect();
    let added: Vec<String> = cur
        .iter()
        .filter(|x| !prior_set.contains(x))
        .cloned()
        .collect();
    let removed: Vec<String> = prior
        .iter()
        .filter(|x| !cur_set.contains(x))
        .cloned()
        .collect();
    if added.is_empty() && removed.is_empty() {
        return None;
    }
    Some((seen_rev, added, removed))
}

/// F14: the compact "What changed" section above the prose. Bounded: at
/// most three added and three removed lines, then a "+N more" note; the
/// preserved-versions disclosure above carries the rest.
fn what_changed_html(conn: &Connection, s: &Story) -> String {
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

/// F15: "Read next" — the next story in the frozen visit after this one
/// that the reader has not read at its current revision. Navigation only:
/// the visit is never recomposed here (S06 rule), and a story read at an
/// older revision still counts as worth reading again.
fn read_next(conn: &Connection, s: &Story) -> Option<Story> {
    let (ids, _) = active_visit(conn)?;
    let pos = ids.iter().position(|id| *id == s.id)?;
    let reads = read_map(conn);
    for id in ids.iter().skip(pos + 1) {
        let Some(story) = get_story(conn, *id) else {
            continue; // pruned or gone: keep looking
        };
        let read_rev = reads.get(&story.id).copied().unwrap_or(0);
        if read_rev != story.revision {
            return Some(story);
        }
    }
    None
}

fn read_next_html(conn: &Connection, s: &Story) -> String {
    let Some(next) = read_next(conn, s) else {
        return String::new();
    };
    format!(
        "<p class=\"note read-next\">Read next: <a href=\"/story/{id}\" data-action=\"open-sheet\" data-id=\"{id}\">{title}</a></p>",
        id = next.id,
        title = esc(&next.title)
    )
}

/// F16: honest reading-time estimate: ~200 words per minute, whole
/// minutes, hidden under ~40 words so thin pages stay clean. Deterministic;
/// an estimate, never a claim about the reader.
fn reading_time(body: &str) -> Option<i64> {
    let words = i64::try_from(body.split_whitespace().count()).unwrap_or(i64::MAX);
    if words < 40 {
        return None;
    }
    Some(((words + 100) / 200).max(1))
}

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
    // F17: the bare "Comments" placeholder (HN/Lobsters link submissions)
    // renders as the clean link-only state; the shared parse-time rule
    // keeps newly stored text identical, this covers rows stored before.
    if is_comments_placeholder(&b) {
        return String::new();
    }
    // Politico video items store "<title> lead image" (the item's h3 plus
    // the image caption) as the entire body and summary: a repeated
    // headline and a caption, no article text. Only that exact shape is
    // dropped, so prose mentioning a lead image is kept.
    if !title.trim().is_empty() && b.eq_ignore_ascii_case(&format!("{} lead image", title.trim())) {
        return String::new();
    }
    // Reddit/HN-style lead-in: the shared parse-time rule drops the
    // volatile "submitted by x to y N points | M comments" boilerplate
    // and its bare link; newly stored text is already clean, this keeps
    // older rows rendering the same.
    b = strip_submitted_by_lead_in(&b);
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
/// F2: a model summary replaces this path — its grounded entries render
/// in the gist panel, and its NONE verdict suppresses the timeline
/// entirely. Only the honest-degradation cases (no summary, or an
/// extractive one) keep the extractive timeline.
fn story_timeline(conn: &Connection, s: &Story) -> String {
    if let Some(sum) = summary_for(conn, s.id, s.revision)
        && sum["model"].as_str().is_some_and(|m| m != "extractive")
    {
        return String::new();
    }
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

/// G39: one RFC 9110 byte range over a resource of length `len`, for the
/// media route so browsers can seek video. Anything that is not a single
/// satisfiable byte range serves the whole resource (multipart ranges and
/// malformed specs are ignored per the RFC); only a genuinely unsatisfiable
/// request gets a 416.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ByteRange {
    /// Serve the whole resource.
    Whole,
    /// The spec is valid but cannot be met by this length.
    Unsatisfiable,
    /// Inclusive `start..=end`.
    Span(u64, u64),
}

pub(crate) fn parse_byte_range(header: Option<&String>, len: u64) -> ByteRange {
    let Some(v) = header else {
        return ByteRange::Whole;
    };
    let Some(spec) = v.strip_prefix("bytes=") else {
        return ByteRange::Whole;
    };
    if spec.contains(',') {
        return ByteRange::Whole; // multipart ranges: not supported
    }
    let Some((start_s, end_s)) = spec.split_once('-') else {
        return ByteRange::Whole;
    };
    if start_s.is_empty() {
        // bytes=-suffix: the last `suffix` bytes of the resource.
        let Ok(suffix) = end_s.parse::<u64>() else {
            return ByteRange::Whole;
        };
        if suffix == 0 || len == 0 {
            return ByteRange::Unsatisfiable;
        }
        return ByteRange::Span(len - suffix.min(len), len - 1);
    }
    let Ok(start) = start_s.parse::<u64>() else {
        return ByteRange::Whole;
    };
    if start >= len {
        return ByteRange::Unsatisfiable;
    }
    let end = if end_s.is_empty() {
        len - 1
    } else {
        let Ok(e) = end_s.parse::<u64>() else {
            return ByteRange::Whole;
        };
        e.min(len - 1) // an end past the resource is clamped, not refused
    };
    if end < start {
        return ByteRange::Unsatisfiable;
    }
    ByteRange::Span(start, end)
}

/// Stream at most `max` bytes from `file`, starting at `start`, in bounded
/// chunks (never load a whole video into RAM); stops early on a broken pipe.
pub(crate) fn stream_bounded(
    stream: &mut TcpStream,
    file: &mut std::fs::File,
    start: u64,
    max: u64,
) {
    if std::io::Seek::seek(file, std::io::SeekFrom::Start(start)).is_err() {
        return;
    }
    let mut reader = std::io::BufReader::new(file);
    let mut buf: Vec<u8> = vec![0u8; 64 * 1024];
    let mut remaining = max;
    while remaining > 0 {
        let Ok(want) = usize::try_from(remaining.min(buf.len() as u64)) else {
            break;
        };
        match reader.read(&mut buf[..want]) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stream.write_all(&buf[..n]).is_err() {
                    break;
                }
                remaining -= n as u64;
            }
        }
    }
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
    parse_request_from(&mut reader)
}

/// The request parser over any `BufRead` (G27 fuzz seam: the suite feeds it
/// arbitrary bytes without a socket). Behaviour is identical to the socket
/// wrapper: one request per connection, bounded lines and headers, no
/// chunked bodies, a 1 MB Content-Length cap.
fn parse_request_from<R: BufRead>(reader: &mut R) -> Result<Option<ParsedRequest>, ()> {
    let Some(line) = read_limited_line(reader, MAX_LINE_BYTES)? else {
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
        let Some(line) = read_limited_line(reader, MAX_LINE_BYTES)? else {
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
    // robots.txt is the publisher's crawling preference (etiquette, not a
    // security boundary): fail-open, and the refusal is recorded so the owner
    // can see why a full text is missing.
    if !robots_allows(url, 10) {
        return Err("robots.txt disallows this URL".to_string());
    }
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

/// G28: one scheduler upkeep pass, split out of the thread loop so tests can
/// pin the clock and the database and verify the wiring: run due jobs, then
/// upkeep, retention and derived bounding, then top the queues back up and
/// report honest telemetry. The article-drain config is read per pass, so an
/// owner config edit takes effect on the next tick.
fn scheduler_pass(conn: &Connection, now_ts: i64) -> String {
    let mut ran = 0;
    // G13: the owner carries this process's pid so a shutdown can
    // requeue exactly the leases it still holds.
    let owner = format!("scheduler:{}", std::process::id());
    while ran < 20 && run_one_job(conn, &owner, now_ts).is_some() {
        ran += 1;
    }
    // The head is recomposed on the reader's clean visit, never by the
    // scheduler: a visit's pages must stay frozen underfoot.
    let upkeep = maintenance_tick(conn, now_ts);
    let pruned = auto_prune_if_due(conn, now_ts);
    let (rev_stubbed, rev_dropped) = bound_revisions_if_due(conn, now_ts);
    let gists = enqueue_visible_summaries(conn, 30);
    // F10: drop comparisons whose cited evidence no longer
    // verifies before the queue pass, so they re-qualify today.
    let cmp_dropped = sweep_stale_comparisons(conn);
    let comparisons = enqueue_visit_comparisons(conn, 20);
    let saved_gists = enqueue_saved_summaries(conn, 5);
    let clusters = enqueue_cluster_judgments(conn, 10);
    // The backlog drain rides the owner's article-fetch master switch:
    // fetch.articles.enabled = false stops both the per-ingest fetches and
    // the drain (2026-12-30).
    let entries = config_entries();
    let (articles_enabled, _) = article_fetch_config(&entries);
    let backlog = article_backlog_config(&entries);
    let articles = if articles_enabled {
        enqueue_thin_article_fetches(conn, backlog)
    } else {
        0
    };
    let jobs_pruned = prune_finished_jobs(conn, now_ts);
    // G18: weekly live-DB integrity pass between drills.
    if let Some(msg) = weekly_quick_check(conn, now_ts) {
        println!("scheduler: {msg}");
    }
    // Regular maintenance telemetry: run the same detection pass the
    // `rainbow health` command uses and log anything it finds, so a
    // stalled source, stuck lease or exhausted budget shows up in the
    // journal without anyone asking.
    let issues = health_checks(conn, now_ts);
    for issue in &issues {
        println!(
            "scheduler: health [{}] {}: {}",
            issue.severity, issue.area, issue.message
        );
    }
    format!(
        "scheduler: tick done, jobs={ran}, upkeep={upkeep}, auto_pruned={pruned}, rev_stubbed={rev_stubbed}, rev_orphans_dropped={rev_dropped}, gist_jobs={gists}, comparison_jobs={comparisons}, cmp_dropped={cmp_dropped}, saved_gist_jobs={saved_gists}, cluster_jobs={clusters}, article_jobs={articles}, jobs_pruned={jobs_pruned}"
    )
}

fn spawn_scheduler(stop: Arc<AtomicBool>) {
    let entries = config_entries();
    let (enabled, interval, _) = scheduler_config(&entries);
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
            println!("{}", scheduler_pass(&conn, now()));
        }
    });
}

/// Reclaims an in-flight connection slot when the request thread finishes,
/// including by panicking. Without this a panicking handler would skip the
/// decrement and leak a slot forever; after `MAX_CONNECTIONS` panics the whole
/// server would 503 every request. Drop runs during unwinding, so the counter
/// is always balanced.
struct ActiveGuard(Arc<AtomicUsize>);
impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn serve(bind: &str) {
    let conn = open_db();
    seed(&conn);
    drop(conn);
    // Honest startup: an unknown config key is a typo that silently
    // disables the owner's intent; name it in the journal (the same keys
    // `rainbow validate` and `rainbow doctor` report). Non-fatal: a typo
    // must not take a running feed down.
    let cfg = std::fs::read_to_string(data_dir().join("config.toml")).unwrap_or_default();
    let (_, unknown) = parse_config(&cfg);
    for k in &unknown {
        eprintln!(
            "rainbow: unknown config key: {k} - run `rainbow validate` (the feed keeps serving)"
        );
    }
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
    // G13: non-blocking accept so the stop flag can end the loop. The
    // poll interval bounds how long an idle-period connection waits for
    // the next poll: at 1 ms that is negligible (an idle poll costs one
    // EAGAIN syscall, ~1000/s), while the original 25 ms poll added up to
    // 25 ms to every request that arrived while the listener slept (R1
    // finding 2: /feed median 21 ms against the 10 ms budget).
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|e| err_exit(&format!("set_nonblocking: {e}")));
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok((mut s, _addr)) = listener.accept() else {
            // WouldBlock (nothing pending) or a transient error: retry.
            std::thread::sleep(std::time::Duration::from_millis(1));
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
        let guard = ActiveGuard(Arc::clone(&active));
        // Referencing the guard inside the closure forces the move-capture,
        // so its Drop reclaims the slot when the thread finishes, including
        // if handle() panics during unwinding.
        std::thread::spawn(move || {
            router::handle(&mut s);
            drop(guard);
        });
    }
    // G13: bounded drain — let in-flight requests finish, then move on.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while active.load(Ordering::SeqCst) > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    // G13: hand back any lease this process still holds so the next
    // process resumes the work immediately instead of waiting out the
    // lease expiry (and the health check never sees a stuck lease).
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

/// The daily model budget for a task: `model.{task}.daily_limit` when
/// configured positive, else the code default. Single source of truth —
/// `resolve_strategy`, `task_budget_remaining`, the figures seam and the
/// health checks all read the same key, so a limit can never be parsed
/// two different ways.
fn task_daily_limit(entries: &[(String, String)], task: &str) -> i64 {
    entries
        .iter()
        .find(|(k, _)| k == &format!("model.{task}.daily_limit"))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(10)
}

/// Units of a task's daily budget claimed so far (UTC day boundary,
/// mirroring `claim_budget`). Read-only; never charges.
fn task_budget_used(conn: &Connection, task: &str, now: i64) -> i64 {
    let day = now.div_euclid(86_400);
    conn.query_row(
        "SELECT used FROM budget_claims WHERE task=?1 AND day=?2",
        params![task, day],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

/// Today's model budget usage per task ("task=used/limit"), for the
/// health line. An exhausted budget already warns via
/// `health_budget_issues`; this shows headroom while budgets are still
/// live, so a task approaching its cap is visible before stories fall
/// back to extractive gists for the rest of the day. Tasks with no
/// configured limit and no usage are left out.
fn health_budget_line(conn: &Connection, entries: &[(String, String)], now: i64) -> Option<String> {
    let mut parts = Vec::new();
    for task in [
        "ask",
        "research",
        "figures",
        "summary",
        "comparison",
        "cluster",
    ] {
        let configured = entries
            .iter()
            .any(|(k, _)| k == &format!("model.{task}.daily_limit"));
        let used = task_budget_used(conn, task, now);
        if configured || used > 0 {
            parts.push(format!(
                "{task}={}/{}",
                used,
                task_daily_limit(entries, task)
            ));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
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
    let limit = task_daily_limit(entries, task);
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
    let limit = task_daily_limit(entries, task);
    let used = task_budget_used(conn, task, now);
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
    // Story-page read-path components (T37 follow-up, 2026-12-31): the
    // story page assembles per-request panels; timing each piece in
    // process separates store-size scans from fixed page work.
    let story = conn
        .query_row(
            "SELECT id FROM stories ORDER BY significance DESC, published DESC, id DESC LIMIT 1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .ok();
    let mut s_same = Vec::new();
    let mut s_related = Vec::new();
    let mut s_quotes = Vec::new();
    let mut s_background = Vec::new();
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
        if let Some(id) = story
            && let Some(s) = get_story(&conn, id)
        {
            let t = std::time::Instant::now();
            let same = model_same_set(&conn);
            s_same.push(t.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(same.len());
            let t = std::time::Instant::now();
            let rel = related_versions_same(&conn, &s, &same);
            s_related.push(t.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(rel.len());
            let t = std::time::Instant::now();
            let q = quotes_for(&conn, &s);
            s_quotes.push(t.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(q.len());
            let t = std::time::Instant::now();
            let bg = background_for(&conn, &s, &same);
            s_background.push(t.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(bg.len());
        }
    }
    println!("bench ({n} iterations, median ms)");
    println!("  load_stories_learned_lite: {:.2}", median(lite));
    println!("  unseen_stories+dedupe:     {:.2}", median(unseen));
    println!("  visit page-2 load:         {:.2}", median(page2));
    if !s_same.is_empty() {
        println!("  story: model_same_set:      {:.2}", median(s_same));
        println!("  story: related_versions:    {:.2}", median(s_related));
        println!("  story: quotes_for:          {:.2}", median(s_quotes));
        println!("  story: background_for:      {:.2}", median(s_background));
    }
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
    issues.extend(health_retention_issues(conn, now, &entries));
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

/// Retention-backlog signal. Auto-prune runs at most once a day (S01, gated
/// by `last_auto_prune`), so on a healthy system the oldest unsaved story is
/// at most about window+1d — anything older should already be gone. Unsaved
/// stories well past that mean auto-prune is not keeping up (scheduler off,
/// repeated prune failures, or a pre-retention binary). The predicate matches
/// `try_prune_old_at` exactly, so the count is what a prune now would remove;
/// saved stories are kept by design and excluded. Skipped when retention is
/// disabled (`retention_days` is None), where old stories are expected. The
/// grace (window + 2d) is one day past the healthy worst case, so a transient
/// same-day backlog stays silent. Operational diagnostic, not a feed
/// threshold: same judgment-call band as the jobs/disk checks.
fn health_retention_issues(
    conn: &Connection,
    now: i64,
    entries: &[(String, String)],
) -> Vec<HealthIssue> {
    let mut issues = Vec::new();
    let Some(days) = retention_days(entries) else {
        return issues;
    };
    let window = days.saturating_mul(86_400);
    let cutoff = now.saturating_sub(window);
    let Ok(mut st) = conn.prepare(
        "SELECT COUNT(*), MIN(published) FROM stories WHERE published < ?1 AND id NOT IN (SELECT story_id FROM saved)",
    ) else {
        return issues;
    };
    let Ok((backlog, oldest)) = st.query_row([cutoff], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
    }) else {
        return issues;
    };
    if backlog == 0 {
        return issues;
    }
    let oldest_age = oldest.map_or(0, |o| now.saturating_sub(o));
    if oldest_age > window + 2 * 86_400 {
        let last = maintenance_value(conn, "last_auto_prune")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        let since = if last > 0 {
            relative_time(last, now)
        } else {
            "never".to_string()
        };
        let oldest_days = oldest_age / 86_400;
        issues.push(HealthIssue {
            severity: "warn",
            area: "retention",
            message: format!(
                "retention backlog: {backlog} unsaved stories past the {days}d window, oldest {oldest_days}d (auto-prune last ran {since})"
            ),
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
    for task in ["ask", "research", "summary", "comparison", "cluster"] {
        if strategy_for(entries, task) != "model" {
            continue;
        }
        let limit = task_daily_limit(entries, task);
        let used = task_budget_used(conn, task, now);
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

/// G22: one database copy that lives outside the retention scheme
/// (timestamped `backups/rainbow-*.sqlite3` files and `backup.sqlite3`).
/// `in_backups` marks manual names that already sit in backups/.
struct StrayCopy {
    path: PathBuf,
    name: String,
    bytes: u64,
    age_days: i64,
    in_backups: bool,
}

/// G22: true for retention-scheme names inside backups/:
/// `rainbow-YYYYMMDD-HHMMSS.sqlite3` (the scheduled timer's format,
/// pruned to the newest 14 by the backup script).
fn retention_backup_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("rainbow-") else {
        return false;
    };
    let Some(stem) = rest.strip_suffix(".sqlite3") else {
        return false;
    };
    let Some((date, time)) = stem.split_once('-') else {
        return false;
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    date.len() == 8 && time.len() == 6 && digits(date) && digits(time)
}

/// G22: find database copies the retention scheme does not manage:
/// `*.sqlite3*` siblings of the live DB (`.bak-*`, `.pre-migration`,
/// `.pre-restore`, manual names) and non-timestamped files inside
/// backups/. WAL/journal companions of the live DB are not strays.
/// Reporting only; nothing is deleted here.
fn stray_db_copies(dir: &Path, now: i64) -> Vec<StrayCopy> {
    fn record(out: &mut Vec<StrayCopy>, path: PathBuf, now: i64, in_backups: bool) {
        let Ok(m) = std::fs::metadata(&path) else {
            return;
        };
        let age = m
            .modified()
            .ok()
            .and_then(|mt| backup_age_days(now, mt))
            .unwrap_or(0);
        let name = match path.file_name() {
            Some(n) => n.to_string_lossy().into_owned(),
            None => String::new(),
        };
        out.push(StrayCopy {
            name,
            bytes: m.len(),
            age_days: age,
            in_backups,
            path,
        });
    }
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let path = e.path();
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if !path.is_file() || !name.contains(".sqlite3") {
                continue;
            }
            if name == "rainbow.sqlite3" || name == "backup.sqlite3" {
                continue;
            }
            if name.ends_with("-wal") || name.ends_with("-shm") || name.ends_with("-journal") {
                continue;
            }
            record(&mut out, path, now, false);
        }
    }
    if let Ok(rd) = std::fs::read_dir(dir.join("backups")) {
        for e in rd.flatten() {
            let path = e.path();
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if !path.is_file() || !name.ends_with(".sqlite3") || retention_backup_name(&name) {
                continue;
            }
            record(&mut out, path, now, true);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// G22: move root-level strays older than `days` into `backups/` (never
/// delete; a name collision leaves the copy in place and is reported).
/// Asset sidecars travel with their database. Returns (moved, kept) name
/// pairs so the caller can print exactly what happened.
fn consolidate_strays(copies: &[StrayCopy], days: i64) -> (Vec<String>, Vec<String>) {
    let mut moved = Vec::new();
    let mut kept = Vec::new();
    for c in copies {
        if c.in_backups || c.age_days < days {
            continue;
        }
        let Some(dir) = c.path.parent() else {
            continue;
        };
        let target = dir.join("backups").join(&c.name);
        if target.exists() {
            kept.push(format!("{} (target exists)", c.name));
            continue;
        }
        match std::fs::rename(&c.path, &target) {
            Ok(()) => {
                // Asset sidecars follow the backup_assets_dir convention
                // (`with_extension("assets")`) and travel with the DB.
                let side = c.path.with_extension("assets");
                if side.is_dir() {
                    let _ = std::fs::rename(&side, target.with_extension("assets"));
                }
                moved.push(c.name.clone());
            }
            Err(e) => kept.push(format!("{} ({e})", c.name)),
        }
    }
    (moved, kept)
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
    // Queued jobs whose retry backoff window has not passed yet: a rising
    // count here alongside last_error reasons means recent transient faults
    // (e.g. model eviction) are being spaced out instead of re-run at once.
    let jobs_backing_off = count(&format!(
        "SELECT COUNT(*) FROM jobs WHERE status='queued' AND retry_after > {now}"
    ));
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
        "stories={stories} (24h={recent_24h}, 7d={recent_7d}) sources_healthy={healthy_sources}/{enabled_sources} jobs queued={jobs_queued} backing_off={jobs_backing_off} leased={jobs_leased} disk_free_mb={free_mb} revisions={rev_rows} rev_body_bytes={rev_bytes}"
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
    // Today's model budget usage per task (used/limit); an exhausted
    // budget already warns via health_budget_issues, this shows headroom.
    if let Some(line) = health_budget_line(&conn, &entries, now) {
        out_line!("model budgets today: {line}");
    }
    // H1: per-source feed anomalies (shared/missing item links) also show
    // here; they clear on the next clean fetch of each source.
    if let Ok(mut st) =
        conn.prepare("SELECT name, note FROM sources WHERE note <> '' ORDER BY name")
        && let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
    {
        for (name, note) in rows.flatten() {
            out_line!("source note {name}: {note}");
        }
    }
    // Failed jobs used to be countable but not diagnosable; each kind that
    // failed in the last 24h shows its count and the newest recorded reason.
    let failed_kinds: Vec<(String, i64)> = conn
        .prepare(
            "SELECT kind, COUNT(*) FROM jobs WHERE status='failed' AND created > ?1 GROUP BY kind ORDER BY COUNT(*) DESC",
        )
        .map_err(|_| ())
        .and_then(|mut st| {
            st.query_map([now - 86_400], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
                .map(|rows| rows.filter_map(Result::ok).collect())
                .map_err(|_| ())
        })
        .unwrap_or_default();
    for (kind, n) in failed_kinds {
        let err: String = conn
            .query_row(
                "SELECT last_error FROM jobs WHERE kind=?1 AND status='failed' ORDER BY id DESC LIMIT 1",
                params![kind],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let err = if err.is_empty() {
            "none".to_string()
        } else {
            err
        };
        out_line!("job failures 24h: {kind}={n} latest_error={err}");
    }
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
pub(crate) fn collapse_feed_items(items: Vec<Story>) -> (Vec<Story>, usize, usize) {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    let (mut collapsed, mut unkeyed) = (0, 0);
    for it in items {
        // H9: comparison-only canonical key; the stored URL is untouched,
        // so tracking/slash variants of one link collapse here.
        let key = canonical_compare_key(&it.url);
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

/// Learned preference topics are short labels too, but they name story
/// topics (which feeds set), so the bound is more generous than
/// `MAX_SOURCE_TOPIC`. It keeps a client from storing arbitrarily large
/// strings in preferences/diary: the request body cap is ~1 MB and
/// repeatable across requests.
const MAX_PREFERENCE_TOPIC: usize = 200;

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
/// G24: "Retry now" clears the exponential backoff so the next scheduler
/// tick tries the source again immediately.
fn reset_source_backoff(conn: &Connection, id: i64) -> bool {
    conn.execute(
        "UPDATE sources SET next_retry=0, fail_count=0 WHERE id=?1",
        params![id],
    )
    .is_ok_and(|n| n > 0)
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

/// G24: source names whose newest story is over a week old. Healthy feeds
/// can be not-modified for days, so this is a marker, not a failure.
fn quiet_source_names(conn: &Connection, now: i64) -> HashSet<String> {
    let mut quiet = HashSet::new();
    if let Ok(mut st) =
        conn.prepare("SELECT source, MAX(created) AS latest FROM stories GROUP BY source")
        && let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
    {
        for (name, latest) in rows.flatten() {
            if now - latest > 7 * 86_400 {
                quiet.insert(name);
            }
        }
    }
    quiet
}

/// G24: the health detail appended after the state word: last check,
/// consecutive failures, next retry and the quiet marker.
fn source_health_detail(fails: i64, retry_at: i64, when: &str, quiet: bool, now: i64) -> String {
    use std::fmt::Write as _;
    let mut detail = String::new();
    if !when.is_empty() {
        let _ = write!(detail, " · {when}");
    }
    if fails > 0 {
        let _ = write!(detail, " · {fails} in a row");
    }
    if retry_at > now {
        let secs = retry_at - now;
        let span = if secs < 3600 {
            format!("{}m", (secs + 59) / 60)
        } else {
            format!("{}h", (secs + 3659) / 3600)
        };
        let _ = write!(detail, " · retry in {span}");
    }
    if quiet {
        detail.push_str(" · quiet 7d");
    }
    detail
}

/// G25: one quoted or bare attribute value out of a tag body.
fn tag_attr(tag: &str, name: &str) -> Option<String> {
    let pat = format!("{name}=");
    let lower = tag.to_lowercase();
    let start = lower.find(&pat)? + pat.len();
    let bytes = tag.as_bytes();
    if start >= bytes.len() {
        return None;
    }
    if bytes[start] == b'"' || bytes[start] == b'\'' {
        let q = bytes[start];
        let end = tag[start + 1..].find(q as char)? + start + 1;
        Some(tag[start + 1..end].to_string())
    } else {
        let end = tag[start..]
            .find([' ', '>', '\t', '\n', '\r'])
            .unwrap_or(tag[start..].len());
        Some(tag[start..start + end].to_string())
    }
}

/// G25: resolve a link href against the page URL (absolute kept, protocol
/// relative and root-relative get the base scheme/host, bare paths replace
/// the last segment). std-only, no url crate.
fn resolve_against(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.to_string();
    }
    let Some(scheme_end) = base.find("://") else {
        return href.to_string();
    };
    let scheme = &base[..scheme_end];
    let rest = &base[scheme_end + 3..];
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if href.starts_with("//") {
        return format!("{scheme}:{href}");
    }
    if href.starts_with('/') {
        return format!("{scheme}://{host}{href}");
    }
    match rest.rfind('/') {
        Some(i) => format!("{scheme}://{}/{href}", &rest[..i]),
        None => format!("{scheme}://{host}/{href}"),
    }
}

/// G25: feed declarations out of an HTML page: `<link rel="alternate">`
/// tags whose type is a feed. Returns (resolved href, title, type); the
/// caller never auto-subscribes. Pure over the page text, fixture-tested.
fn discover_feeds(html: &str, base: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("<link") {
        let after = &rest[i + 5..];
        let Some(end) = after.find('>') else { break };
        let tag = &after[..end];
        rest = &after[end + 1..];
        let rel = tag_attr(tag, "rel").unwrap_or_default().to_lowercase();
        if !rel.split_whitespace().any(|v| v == "alternate") {
            continue;
        }
        let ftype = tag_attr(tag, "type").unwrap_or_default().to_lowercase();
        if !matches!(
            ftype.as_str(),
            "application/rss+xml"
                | "application/atom+xml"
                | "application/feed+json"
                | "application/json"
        ) {
            continue;
        }
        let Some(href) = tag_attr(tag, "href").filter(|h| !h.trim().is_empty()) else {
            continue;
        };
        let title = tag_attr(tag, "title").unwrap_or_default();
        out.push((resolve_against(base, &href), title, ftype));
    }
    out
}

/// G25: guarded fetch (SSRF rules, 1 MB cap via the shared fetch path) plus
/// the link parser. Never subscribes; returns the suggestions or an error.
fn discover_source_feeds(url: &str) -> Result<Vec<(String, String, String)>, String> {
    check_url(url)?;
    // Discovery crawls a page, so robots.txt applies (unlike a subscribed
    // feed, which is an explicit offer).
    if !robots_allows(url, 10) {
        return Err("robots.txt disallows this page".to_string());
    }
    match fetch_conditional(url, "", "", 10) {
        Ok(FetchOutcome::Fresh(body, _, _)) => Ok(discover_feeds(&body, url)),
        Ok(FetchOutcome::NotModified) => Err("page did not return a body".to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// G26: first-run topic packs. Each pack groups starter-OPML topics;
/// the panel shows on /feed only while the store has zero sources, and
/// one POST adds the selected packs (duplicates ignored).
const WELCOME_PACKS: [(&str, &str, &str); 5] = [
    ("news", "World & national news", "world,us"),
    ("tech", "Technology & AI", "ai-tech"),
    ("science", "Science, space & math", "science,astronomy,math"),
    ("culture", "Culture & community", "culture,community"),
    ("health", "Health & medicine", "health"),
];

/// G26: the welcome panel markup. Pure over the starter OPML.
fn welcome_panel_html() -> String {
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

/// G26: add the selected starter packs. Unknown pack names error; feeds
/// already present are ignored (`INSERT OR IGNORE` in `add_source_row`).
fn add_source_packs(conn: &Connection, packs: &[String]) -> Result<i64, String> {
    let mut added = 0i64;
    for key in packs {
        let Some((_, _, topics)) = WELCOME_PACKS.iter().find(|(k, _, _)| k == key) else {
            return Err(format!("unknown pack {key}"));
        };
        for (name, url, topic) in parse_opml(STARTER_OPML) {
            if topics.split(',').any(|w| w == topic) && add_source_row(conn, &name, &url, &topic)? {
                added += 1;
            }
        }
    }
    Ok(added)
}

fn sources_html(conn: &Connection) -> String {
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
                    (
                        reason.trim(),
                        if reason.trim().len() > 90 {
                            format!("{}…", &reason.trim()[..90])
                        } else {
                            reason.trim().to_string()
                        },
                    )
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

fn preferences_html(conn: &Connection) -> String {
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
        "story_tokens",
    ] {
        tx.execute(
            &format!("DELETE FROM {table} WHERE story_id NOT IN (SELECT id FROM stories)"),
            [],
        )
        .map_err(|e| format!("prune {table}: {e}"))?;
    }
    // R01: browser navigation audit rows are not story-linked, so bound them by
    // the same retention window instead of the story cascade.
    tx.execute("DELETE FROM browser_log WHERE created < ?1", [cutoff])
        .map_err(|e| format!("prune browser_log: {e}"))?;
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
    let pruned = match retention_days(&config_entries()) {
        Some(days) => {
            let last = maintenance_value(conn, "last_auto_prune")
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            if auto_prune_due(last, now_ts) {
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
            } else {
                0
            }
        }
        None => 0,
    };
    // G23: orphaned derived rows get their own daily gate, so the sweep
    // also runs when retention is disabled.
    let last = maintenance_value(conn, "last_derived_sweep")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    if auto_prune_due(last, now_ts) {
        let (judgments, listen, pairings) = sweep_orphaned_derived(conn, now_ts);
        if judgments + listen + pairings > 0 {
            println!(
                "derived sweep: judgments={judgments} listen_cache={listen} pairings={pairings}"
            );
        }
        if !set_maintenance_value(conn, "last_derived_sweep", &now_ts.to_string()) {
            eprintln!("derived sweep: could not record last_derived_sweep");
        }
    }
    pruned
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

/// G23: keys of derived rows that reference something gone:
/// `cluster_judgments` whose URL pair no longer exists in stories, and
/// `listen_cache` rows whose story id no longer exists. Unparseable keys
/// are kept (never delete on a guess).
fn orphaned_derived_keys(conn: &Connection) -> (Vec<String>, Vec<String>) {
    let mut urls = HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT url FROM stories")
        && let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0))
    {
        urls.extend(rows.flatten());
    }
    let mut ids = HashSet::new();
    if let Ok(mut st) = conn.prepare("SELECT id FROM stories")
        && let Ok(rows) = st.query_map([], |r| r.get::<_, i64>(0))
    {
        ids.extend(rows.flatten());
    }
    let mut judgments = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT key FROM cluster_judgments")
        && let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0))
    {
        for key in rows.flatten() {
            let Some((a, b)) = key.split_once('|') else {
                continue;
            };
            if !urls.contains(a) || !urls.contains(b) {
                judgments.push(key);
            }
        }
    }
    let mut listen = Vec::new();
    if let Ok(mut st) = conn.prepare("SELECT key FROM listen_cache")
        && let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0))
    {
        for key in rows.flatten() {
            let orphan = match key.split_once(':') {
                Some((id, _)) => matches!(id.parse::<i64>(), Ok(n) if !ids.contains(&n)),
                None => false,
            };
            if orphan {
                listen.push(key);
            }
        }
    }
    (judgments, listen)
}

/// G23: how many derived rows reference something gone (the sweep would
/// delete them). Reported by `maintain audit`.
fn orphaned_derived_counts(conn: &Connection, now: i64) -> (i64, i64, i64) {
    let (judgments, listen) = orphaned_derived_keys(conn);
    let expired = conn
        .query_row(
            "SELECT COUNT(*) FROM pairings WHERE expires<?1",
            params![now],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0);
    (
        i64::try_from(judgments.len()).unwrap_or(0),
        i64::try_from(listen.len()).unwrap_or(0),
        expired,
    )
}

/// G23: delete derived rows that reference something gone: cluster
/// judgments whose URLs no longer exist, `listen_cache` rows for missing
/// stories, expired pairings. Returns the deleted counts as
/// (judgments, listen cache, pairings).
fn sweep_orphaned_derived(conn: &Connection, now: i64) -> (i64, i64, i64) {
    let (judgments, listen) = orphaned_derived_keys(conn);
    let mut jd = 0usize;
    for key in &judgments {
        jd += conn
            .execute("DELETE FROM cluster_judgments WHERE key=?1", params![key])
            .unwrap_or(0);
    }
    let mut ls = 0usize;
    for key in &listen {
        ls += conn
            .execute("DELETE FROM listen_cache WHERE key=?1", params![key])
            .unwrap_or(0);
    }
    let pair = conn
        .execute("DELETE FROM pairings WHERE expires<?1", params![now])
        .unwrap_or(0);
    (
        i64::try_from(jd).unwrap_or(0),
        i64::try_from(ls).unwrap_or(0),
        i64::try_from(pair).unwrap_or(0),
    )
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

static PAIR_RATE: Mutex<Option<(i64, u32)>> = Mutex::new(None);
// Fixed-window rate limits for the expensive endpoints (see window_rate_allowed).
// Generous for human use on a home LAN, bounded against hammering: ask scans
// the corpus (and may call the model), research enqueues a model job,
// discover performs an outbound fetch per request.
static ASK_RATE: Mutex<Option<(i64, u32)>> = Mutex::new(None);
static RESEARCH_RATE: Mutex<Option<(i64, u32)>> = Mutex::new(None);
static DISCOVER_RATE: Mutex<Option<(i64, u32)>> = Mutex::new(None);
pub(crate) const ASK_RATE_LIMIT: u32 = 20;
pub(crate) const RESEARCH_RATE_LIMIT: u32 = 20;
pub(crate) const DISCOVER_RATE_LIMIT: u32 = 6;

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

/// G10: fail closed. There is deliberately no clock+pid fallback: a
/// guessable session token is worse than no session at all. If
/// /dev/urandom is unavailable or unreadable, return None and let the
/// caller refuse pairing with 503 instead of minting a weak cookie.
fn random_session_token() -> Option<String> {
    let mut f = std::fs::File::open("/dev/urandom").ok()?;
    session_token_from(&mut f)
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

/// G22: list (and optionally consolidate) database copies outside the
/// retention scheme. Dry run unless --prune-older-than <days>; nothing is
/// ever deleted, old copies are moved into backups/.
fn backups_audit_cmd(args: &[String]) {
    let dir = data_dir();
    let prune_after = match args.iter().position(|a| a == "--prune-older-than") {
        Some(i) => match args.get(i + 1).and_then(|d| d.parse::<i64>().ok()) {
            Some(d) if d >= 0 => Some(d),
            _ => {
                eprintln!("--prune-older-than needs a non-negative integer");
                std::process::exit(2);
            }
        },
        None => None,
    };
    let copies = stray_db_copies(&dir, now());
    if copies.is_empty() {
        println!("no stray database copies (retention scheme covers everything)");
        return;
    }
    println!("stray database copies outside the retention scheme:");
    for c in &copies {
        let where_ = if c.in_backups { "backups/" } else { "" };
        println!(
            "  {where_}{}  {} KiB  {}d old",
            c.name,
            c.bytes.div_ceil(1024),
            c.age_days
        );
    }
    match prune_after {
        None => println!(
            "dry run: pass --prune-older-than <days> to move older copies into backups/ (nothing is deleted)"
        ),
        Some(days) => {
            let (moved, kept) = consolidate_strays(&copies, days);
            for name in &moved {
                println!("moved into backups/: {name}");
            }
            for name in &kept {
                println!("left in place: {name}");
            }
            if moved.is_empty() {
                println!("nothing older than {days}d to move");
            }
        }
    }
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
        let (judgments, listen, pairings) = orphaned_derived_counts(&conn, now());
        println!(
            "orphaned derived rows (swept daily): judgments={judgments} listen_cache={listen} expired_pairings={pairings}"
        );
        return;
    }
    if args.first().map(String::as_str) == Some("backups-audit") {
        backups_audit_cmd(args);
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
            "usage: rainbow maintain prune <days> | revisions | health | disk | audit <days> | backups-audit [--prune-older-than <days>] | vacuum"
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

fn commit_job(conn: &Connection, id: i64, owner: &str, now: i64) -> bool {
    conn.execute("UPDATE jobs SET status='done', done_at=?1 WHERE id=?2 AND status='leased' AND lease_owner=?3", (now, id, owner)).is_ok_and(|n| n == 1)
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
                "Rainbow 0.1.0 (local v1)\n\nUsage:\n  rainbow init\n  rainbow serve [bind]            # default 127.0.0.1:8181\n  rainbow ingest [url ...]        # RSS/Atom/JSON Feed, SSRF-guarded\n  rainbow add-source <name> <url> [topic]\n  rainbow sources install|list|export|import <file>\n  rainbow ask <question>          # extractive, cited\n  rainbow fetch-article <id>       # full text for one story (guarded)\n  rainbow doctor | health | validate | backup [path] | restore <path> | drill\n  rainbow maintain | reindex | drift | budget | enqueue | worker\n  rainbow prefer | worth-it | diary | learning | ranking\n  rainbow scout | pair | browse | media\n  rainbow export-data | bench | eval | experiment"
            );
        }
    }
}

// G19: the inline test module moved to src/tests/*, one file per area.
#[cfg(test)]
#[path = "tests/auth.rs"]
mod tests_auth;
#[cfg(test)]
#[path = "tests/backup.rs"]
mod tests_backup;
#[cfg(test)]
#[path = "tests/common.rs"]
mod tests_common;
#[cfg(test)]
#[path = "tests/fuzz.rs"]
mod tests_fuzz;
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
